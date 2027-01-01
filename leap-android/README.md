# LEAP Discovery for Android

A small native Android app that finds LEAP HTTP services on connected local Wi-Fi and Ethernet networks. It shows each service's instance name, actual DNS-SD target hostname, IPv4 addresses, and port. Open a node's web interface by numeric IP or copy its address. No account, Internet connection, location permission, or cloud service is required.

## Requirements

- Android 8.0 (API 26) or newer.
- A LEAP image containing the DNS-SD changes documented in [local discovery](../docs/local-discovery.md). Older images that only resolve `leap.local` are not discoverable by this app.
- Connect the phone to the node's network, including `LEAP-setup` during provisioning. If Android asks whether to stay on a network without Internet, stay connected.

The app browses `_http._tcp.local.` and only displays resolved services with `product=leap`. JmDNS exposes the actual SRV target hostname even on Android versions whose native NSD API does not expose it. Discovery binds to each local network's IPv4 interface, not the default Internet connection, and uses a Wi-Fi multicast lock while the Activity is visible. It watches network/address changes, removes lost services, and stops discovery when the Activity leaves the foreground. Refresh starts a new discovery session and clears old results.

The HTTP endpoint currently uses IPv4, matching the LEAP server. IPv6-only networks are not supported. Firewalls, guest-client isolation, VPN policies, or blocked multicast can still prevent discovery. Services are unauthenticated advertisements, so do not treat the list as proof of identity. The app opens the root URL at the advertised port and ignores arbitrary paths from TXT records.

The app targets Android API 35. It declares Internet, network-state, Wi-Fi-state, and multicast permissions; none require a runtime dialog at this target. Raising the target to API 37 or later requires implementing Android's local-network runtime permission flow for raw multicast discovery.

## Build and install

Install JDK 17 or newer, Android SDK Platform 35, and Build Tools 35.0.0. Set `ANDROID_HOME` to your SDK directory, or add an untracked `local.properties` containing `sdk.dir=/your/sdk/path`.

```sh
./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug
```

The installable development APK is `app/build/outputs/apk/debug/app-debug.apk`. It uses the Android development signing key, not a production release key. Install it on a connected phone with `adb install -r app/build/outputs/apk/debug/app-debug.apk`, or transfer the APK and allow installation from that source. Opening a node launches the phone's external browser.

## Device verification

1. Join `LEAP-setup` and open the app. Confirm the hostname and IP match the node, then open its web interface.
2. Repeat on the configured LAN with two nodes, including one whose hostname differs from `leap.local`. Confirm unrelated HTTP services do not appear.
3. Disconnect a node and wait for its DNS-SD goodbye or cache expiry. Confirm its card disappears. Sudden power loss can take longer than graceful withdrawal.
4. Switch networks, toggle Wi-Fi, refresh, rotate the phone, and background/foreground the app. Old-network cards must disappear and discovery must resume on the new network.
5. Test with mobile data enabled while connected to a local-only setup AP, and with multicast blocked. The latter should show no devices rather than claim none exist.

The orb can build APKs and render Android views in JVM tests, but has no connected Android device. Real Wi-Fi multicast reception and external-browser routing must be verified on a phone.
