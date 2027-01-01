package org.t4eq.leap.discovery;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.LinkAddress;
import android.net.LinkProperties;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.NetworkRequest;
import android.net.wifi.WifiManager;
import android.os.Handler;
import android.os.Looper;
import java.io.IOException;
import java.net.Inet4Address;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import javax.jmdns.JmDNS;
import javax.jmdns.ServiceEvent;
import javax.jmdns.ServiceListener;

/** Foreground-only DNS-SD on local Wi-Fi/Ethernet, including networks without Internet. */
public final class Discovery {
    private static final String TYPE = "_http._tcp.local.";

    public interface Listener {
        void onUpdate(List<LeapDevice> devices, String status, boolean scanning);
    }

    private final ConnectivityManager connectivity;
    private final WifiManager wifi;
    private final Listener listener;
    private final Handler main = new Handler(Looper.getMainLooper());
    // All mutable state below is main-thread owned, except Session.closed.
    private final Map<Network, Session> sessions = new HashMap<>();
    private final Set<Network> networks = new HashSet<>();
    private ExecutorService workers;
    private ConnectivityManager.NetworkCallback callback;
    private WifiManager.MulticastLock multicast;

    public Discovery(Context context, Listener listener) {
        Context app = context.getApplicationContext();
        connectivity = app.getSystemService(ConnectivityManager.class);
        wifi = app.getSystemService(WifiManager.class);
        this.listener = listener;
    }

    public void start() {
        if (callback != null) return;
        workers = Executors.newCachedThreadPool();
        ConnectivityManager.NetworkCallback current = new ConnectivityManager.NetworkCallback() {
            @Override public void onAvailable(Network network) {
                if (callback != this) return;
                networks.add(network);
                update(network, connectivity.getLinkProperties(network));
            }

            @Override public void onLinkPropertiesChanged(Network network, LinkProperties properties) {
                if (callback != this) return;
                networks.add(network);
                update(network, properties);
            }

            @Override public void onLost(Network network) {
                if (callback != this) return;
                networks.remove(network);
                remove(network);
                publish();
            }
        };
        callback = current;
        try {
            if (wifi != null) {
                multicast = wifi.createMulticastLock("leap-discovery");
                multicast.setReferenceCounted(false);
                multicast.acquire();
            }
            // Do not require INTERNET or VALIDATED: LEAP-setup is a local-only AP.
            NetworkRequest request = new NetworkRequest.Builder()
                    .addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
                    .addTransportType(NetworkCapabilities.TRANSPORT_ETHERNET).build();
            connectivity.registerNetworkCallback(request, current, main);
            publish();
        } catch (SecurityException | IllegalArgumentException error) {
            stop();
            listener.onUpdate(new ArrayList<>(), "Discovery could not start. Check network access and try again.", false);
        }
    }

    public void refresh() {
        stop();
        start();
    }

    public void stop() {
        if (callback != null) {
            try {
                connectivity.unregisterNetworkCallback(callback);
            } catch (IllegalArgumentException ignored) {
                // Registration may have failed before the callback was installed.
            }
            callback = null;
        }
        for (Network network : new ArrayList<>(sessions.keySet())) remove(network);
        networks.clear();
        if (multicast != null && multicast.isHeld()) multicast.release();
        multicast = null;
        if (workers != null) workers.shutdown();
        workers = null;
    }

    private void update(Network network, LinkProperties properties) {
        Inet4Address address = null;
        if (properties != null) {
            for (LinkAddress link : properties.getLinkAddresses()) {
                if (link.getAddress() instanceof Inet4Address && !link.getAddress().isLoopbackAddress()) {
                    address = (Inet4Address) link.getAddress();
                    break;
                }
            }
        }
        Session previous = sessions.get(network);
        if (previous != null && previous.address.equals(address)) return;
        remove(network);
        if (address != null) {
            Session session = new Session(network, address);
            sessions.put(network, session);
            workers.execute(() -> {
                try {
                    JmDNS dns = JmDNS.create(session.address, "LEAP-discovery");
                    main.post(() -> {
                        if (!active(session)) {
                            // The executor that created this session may have shut down already.
                            new Thread(() -> close(dns), "leap-discovery-close").start();
                            return;
                        }
                        session.dns = dns;
                        dns.addServiceListener(TYPE, session);
                        publish();
                    });
                } catch (IOException | RuntimeException error) {
                    main.post(() -> {
                        if (!active(session)) return;
                        session.failed = true;
                        publish();
                    });
                }
            });
        }
        publish();
    }

    private boolean active(Session session) {
        return callback != null && !session.closed && sessions.get(session.network) == session;
    }

    private void remove(Network network) {
        Session session = sessions.remove(network);
        if (session == null) return;
        session.closed = true;
        if (session.dns != null) {
            session.dns.removeServiceListener(TYPE, session);
            workers.execute(() -> close(session.dns));
        }
    }

    private static void close(JmDNS dns) {
        try {
            dns.close();
        } catch (IOException ignored) {
            // Closing discovery must never crash the Activity.
        }
    }

    private void publish() {
        List<LeapDevice> devices = new ArrayList<>();
        int failed = 0;
        int ready = 0;
        for (Session session : sessions.values()) {
            devices.addAll(session.devices.values());
            if (session.failed) failed++;
            else if (session.dns != null) ready++;
        }
        devices.sort(Comparator.comparing((LeapDevice device) -> device.name, String.CASE_INSENSITIVE_ORDER)
                .thenComparing(device -> device.hostname).thenComparing(device -> device.url()));
        String status;
        if (networks.isEmpty()) status = "Connect to Wi-Fi or LEAP-setup to find devices.";
        else if (sessions.isEmpty()) status = "Waiting for a local IPv4 address…";
        else if (failed > 0) status = "Discovery failed on " + failed + " network(s). Check your connection and refresh.";
        else if (ready == 0) status = "Starting local discovery…";
        else status = "Listening on " + ready + " local network" + (ready == 1 ? "" : "s") + ". Devices update automatically.";
        listener.onUpdate(devices, status, ready > 0);
    }

    private final class Session implements ServiceListener {
        final Network network;
        final Inet4Address address;
        final Map<String, LeapDevice> devices = new HashMap<>();
        final Set<String> present = new HashSet<>();
        volatile boolean closed;
        JmDNS dns;
        boolean failed;

        Session(Network network, Inet4Address address) {
            this.network = network;
            this.address = address;
        }

        private String key(ServiceEvent event) {
            return event.getName().toLowerCase(Locale.ROOT);
        }

        @Override public void serviceAdded(ServiceEvent event) {
            main.post(() -> {
                if (!active(this)) return;
                present.add(key(event));
                JmDNS source = dns;
                workers.execute(() -> {
                    if (closed) return;
                    try {
                        source.requestServiceInfo(event.getType(), event.getName(), true, 5000);
                    } catch (RuntimeException error) {
                        main.post(() -> {
                            if (!active(this)) return;
                            failed = true;
                            publish();
                        });
                    }
                });
            });
        }

        @Override public void serviceRemoved(ServiceEvent event) {
            main.post(() -> {
                if (!active(this)) return;
                present.remove(key(event));
                devices.remove(key(event));
                publish();
            });
        }

        @Override public void serviceResolved(ServiceEvent event) {
            LeapDevice device = LeapDevice.from(event.getInfo());
            main.post(() -> {
                if (!active(this) || !present.contains(key(event))) return;
                if (device == null) devices.remove(key(event));
                else devices.put(key(event), device);
                publish();
            });
        }
    }
}
