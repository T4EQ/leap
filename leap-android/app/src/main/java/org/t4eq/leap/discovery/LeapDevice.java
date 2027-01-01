package org.t4eq.leap.discovery;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import javax.jmdns.ServiceInfo;

/** A resolved Leap HTTP service, not an authenticated device identity. */
public final class LeapDevice {
    public final String name;
    public final String hostname;
    public final List<String> addresses;
    public final int port;

    public LeapDevice(String name, String hostname, List<String> addresses, int port) {
        this.name = name;
        this.hostname = hostname;
        this.addresses = Collections.unmodifiableList(new ArrayList<>(addresses));
        this.port = port;
    }

    public static LeapDevice from(ServiceInfo info) {
        String hostname = info.getServer();
        if (!"leap".equals(info.getPropertyString("product")) || info.getPort() < 1
                || info.getPort() > 65535 || hostname == null || hostname.isEmpty()) {
            return null;
        }
        List<String> addresses = new ArrayList<>();
        for (java.net.Inet4Address address : info.getInet4Addresses()) {
            if (!address.isAnyLocalAddress() && !address.isLoopbackAddress()
                    && !address.isMulticastAddress()) {
                String literal = address.getHostAddress();
                if (!addresses.contains(literal)) addresses.add(literal);
            }
        }
        if (addresses.isEmpty()) return null;
        Collections.sort(addresses);
        if (hostname.endsWith(".")) hostname = hostname.substring(0, hostname.length() - 1);
        return new LeapDevice(info.getName(), hostname, addresses, info.getPort());
    }

    public String url() {
        return "http://" + addresses.get(0) + (port == 80 ? "" : ":" + port) + "/";
    }
}
