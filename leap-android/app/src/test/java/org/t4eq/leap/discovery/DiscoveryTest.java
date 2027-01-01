package org.t4eq.leap.discovery;

import static org.junit.Assert.*;

import android.content.Context;
import android.net.ConnectivityManager;
import android.net.LinkProperties;
import android.net.Network;
import java.util.ArrayList;
import java.util.List;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.RuntimeEnvironment;
import org.robolectric.Shadows;
import org.robolectric.annotation.Config;

@RunWith(org.robolectric.RobolectricTestRunner.class)
@Config(sdk = {26, 35})
public class DiscoveryTest {
    @Test public void refreshClearsNetworkStateAndIgnoresOldNetworkCallbacks() {
        Context context = RuntimeEnvironment.getApplication();
        ConnectivityManager connectivity = context.getSystemService(ConnectivityManager.class);
        var shadow = Shadows.shadowOf(connectivity);
        List<String> statuses = new ArrayList<>();
        Discovery discovery = new Discovery(context, (devices, status, scanning) -> {
            assertTrue(devices.isEmpty());
            assertFalse(scanning);
            statuses.add(status);
        });
        try {
            discovery.start();
            var old = shadow.getNetworkCallbacks().iterator().next();
            Network network = org.robolectric.shadows.ShadowNetwork.newInstance(71);
            old.onLinkPropertiesChanged(network, new LinkProperties());
            assertEquals("Waiting for a local IPv4 address…", statuses.get(statuses.size() - 1));
            discovery.refresh();
            assertEquals("Connect to Wi-Fi or LEAP-setup to find devices.", statuses.get(statuses.size() - 1));
            int count = statuses.size();
            old.onAvailable(network);
            old.onLinkPropertiesChanged(network, new LinkProperties());
            old.onLost(network);
            assertEquals(count, statuses.size());
            discovery.stop();
            assertTrue(shadow.getNetworkCallbacks().isEmpty());
        } finally {
            discovery.stop();
        }
    }
}
