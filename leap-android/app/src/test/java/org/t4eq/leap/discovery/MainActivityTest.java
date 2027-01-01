package org.t4eq.leap.discovery;

import static org.junit.Assert.*;

import android.content.ClipboardManager;
import android.content.Intent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.TextView;
import java.util.List;
import org.junit.Test;
import org.junit.runner.RunWith;
import org.robolectric.Robolectric;
import org.robolectric.Shadows;
import org.robolectric.annotation.Config;

@RunWith(org.robolectric.RobolectricTestRunner.class)
@Config(sdk = {26, 35})
public class MainActivityTest {
    private View find(View view, String description) {
        if (description.contentEquals(view.getContentDescription() == null ? "" : view.getContentDescription())) return view;
        if (view instanceof ViewGroup) {
            ViewGroup group = (ViewGroup) view;
            for (int i = 0; i < group.getChildCount(); i++) {
                View match = find(group.getChildAt(i), description);
                if (match != null) return match;
            }
        }
        return null;
    }

    @Test public void eachAddressOpensAndCopiesItsOwnNumericEndpoint() {
        try (var activity = Robolectric.buildActivity(MainActivity.class).create()) {
            MainActivity screen = activity.get();
            screen.render(List.of(
                    new LeapDevice("LEAP on leap-2", "leap-2.local", List.of("192.168.8.42", "10.2.0.8"), 8087),
                    new LeapDevice("LEAP on library", "library.local", List.of("192.168.8.16"), 80)),
                    "Listening on 1 local network. Devices update automatically.", true);
            View root = screen.getWindow().getDecorView();
            assertTrue(find(root, "Open http://10.2.0.8:8087/ in your browser").performClick());
            Intent opened = Shadows.shadowOf(screen).getNextStartedActivity();
            assertEquals(Intent.ACTION_VIEW, opened.getAction());
            assertEquals("http://10.2.0.8:8087/", opened.getDataString());
            assertTrue(find(root, "Copy IP address 192.168.8.16").performClick());
            assertEquals("192.168.8.16", screen.getSystemService(ClipboardManager.class)
                    .getPrimaryClip().getItemAt(0).getText().toString());
            screen.render(List.of(), "Connect to Wi-Fi or LEAP-setup to find devices.", false);
            assertNull(find(root, "Copy IP address 192.168.8.16"));
        }
    }
}
