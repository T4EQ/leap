package org.t4eq.leap.discovery;

import static org.junit.Assert.*;
import static org.mockito.Mockito.*;

import java.net.Inet4Address;
import java.net.InetAddress;
import java.util.List;
import javax.jmdns.ServiceInfo;
import org.junit.Test;

public class LeapDeviceTest {
    private ServiceInfo service(String product, int port, String hostname, String... addresses)
            throws Exception {
        ServiceInfo info = mock(ServiceInfo.class);
        when(info.getName()).thenReturn("Village classroom");
        when(info.getServer()).thenReturn(hostname);
        when(info.getPort()).thenReturn(port);
        when(info.getPropertyString("product")).thenReturn(product);
        Inet4Address[] parsed = new Inet4Address[addresses.length];
        for (int i = 0; i < addresses.length; i++) {
            parsed[i] = (Inet4Address) InetAddress.getByName(addresses[i]);
        }
        when(info.getInet4Addresses()).thenReturn(parsed);
        return info;
    }

    @Test public void preservesActualTargetAndAddressesAndUsesNumericHttpUrl() throws Exception {
        LeapDevice device = LeapDevice.from(service("leap", 8087, "leap-2.local.",
                "192.168.8.31", "10.2.4.7", "192.168.8.31", "127.0.0.1", "224.0.0.251"));
        assertNotNull(device);
        assertEquals("Village classroom", device.name);
        assertEquals("leap-2.local", device.hostname);
        assertEquals(List.of("10.2.4.7", "192.168.8.31"), device.addresses);
        assertEquals("http://10.2.4.7:8087/", device.url());
        assertEquals("http://192.168.8.31/", LeapDevice.from(
                service("leap", 80, "leap.local.", "192.168.8.31")).url());
    }

    @Test public void rejectsUnrelatedAndIncompleteServices() throws Exception {
        assertNull(LeapDevice.from(service(null, 80, "printer.local.", "192.168.1.5")));
        assertNull(LeapDevice.from(service("other", 80, "leap.local.", "192.168.1.5")));
        assertNull(LeapDevice.from(service("leap", 0, "leap.local.", "192.168.1.5")));
        assertNull(LeapDevice.from(service("leap", 80, null, "192.168.1.5")));
        assertNull(LeapDevice.from(service("leap", 80, "leap.local.")));
        assertNull(LeapDevice.from(service("leap", 80, "leap.local.", "0.0.0.0")));
    }
}
