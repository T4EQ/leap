# Local discovery

LEAP advertises its HTTP server using systemd-resolved's DNS-SD support. No Avahi daemon is required. The advertisement is available during provisioning and normal operation:

- Service type: `_http._tcp`, in the `local` domain.
- Instance name: `LEAP on %H`, where `%H` is the system hostname.
- Port: `80`, matching the image's `leap-server` service.
- TXT attributes: `product=leap` and `path=/`.

Discovery clients should browse `_http._tcp`, filter for `product=leap`, resolve the service's current addresses and port, and connect to a reachable address. Do not assume the target is always named `leap.local` or keep an IP address indefinitely across network changes. The advertisement is not proof of device identity and must not be treated as authentication.

The image's HTTP server currently listens on IPv4 only. Use the discovered IPv4 address, or ensure an IPv6-first client falls back to IPv4: systemd-resolved may also advertise IPv6 addresses on interfaces such as Ethernet.

The root filesystem overlay installs `/etc/systemd/dnssd/leap.dnssd`. Global `MulticastDNS=yes` enables systemd-resolved's responder, and NetworkManager uses the `systemd-resolved` DNS plugin with `connection.mdns=2` (full resolution and advertisement) as the default for connections, including the temporary LEAP-setup hotspot and the saved client connection. A connection profile that explicitly sets a different mDNS mode overrides this default. The systemd-networkd Ethernet configuration also enables mDNS.

After installing the image, verify on LEAP that `systemd-resolved` is running and `resolvectl status` shows mDNS enabled on the active interface. From a different Linux device on the same network with Avahi tools installed, run `avahi-browse --resolve --terminate _http._tcp` and check the instance, address, port, and TXT attributes above. Repeat on LEAP-setup and on the configured client network, including after a reboot and a network transition. Discovery requires multicast connectivity; it does not fix networks that block mDNS or isolate clients.

If the server port changes, update the DNS-SD advertisement as well. This static advertisement describes the configured endpoint; it is not a server health check.
