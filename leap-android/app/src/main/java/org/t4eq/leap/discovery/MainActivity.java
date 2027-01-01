package org.t4eq.leap.discovery;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.Insets;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.util.Collections;
import java.util.List;

/** Platform-only discovery screen. All discovery callbacks arrive on the main thread. */
public final class MainActivity extends Activity {
    private static final int BACKGROUND = Color.rgb(22, 22, 22);
    private static final int CARD = Color.rgb(43, 43, 43);
    private static final int PRIMARY = Color.rgb(243, 242, 235);
    private static final int SECONDARY = Color.rgb(170, 170, 170);
    private static final int ACCENT = Color.rgb(147, 187, 224);
    private Discovery discovery;
    private LinearLayout devices;
    private TextView statusTitle;
    private TextView statusText;
    private TextView count;
    private ProgressBar progress;

    @Override
    protected void onCreate(Bundle state) {
        setTheme(R.style.AppTheme);
        super.onCreate(state);
        getWindow().setStatusBarColor(BACKGROUND);
        getWindow().setNavigationBarColor(BACKGROUND);
        getWindow().getDecorView().setSystemUiVisibility(
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(BACKGROUND);
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                Insets bars = insets.getInsets(WindowInsets.Type.systemBars()
                        | WindowInsets.Type.displayCutout());
                view.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            } else {
                view.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                        insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            }
            return insets;
        });

        ScrollView scroll = new ScrollView(this);
        scroll.setFillViewport(true);
        scroll.setClipToPadding(false);
        root.addView(scroll, new FrameLayout.LayoutParams(-1, -1));
        FrameLayout center = new FrameLayout(this);
        scroll.addView(center, new ScrollView.LayoutParams(-1, -2));
        LinearLayout page = new LinearLayout(this) {
            @Override
            protected void onMeasure(int widthSpec, int heightSpec) {
                int width = Math.min(MeasureSpec.getSize(widthSpec), dp(760));
                super.onMeasure(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY), heightSpec);
            }
        };
        page.setOrientation(LinearLayout.VERTICAL);
        page.setPadding(dp(24), dp(20), dp(24), dp(24));
        center.addView(page, new FrameLayout.LayoutParams(-1, -2, Gravity.TOP | Gravity.CENTER_HORIZONTAL));

        LinearLayout toolbar = new LinearLayout(this);
        toolbar.setGravity(Gravity.CENTER_VERTICAL);
        TextView brand = text(getString(R.string.app_name), 16, ACCENT, true);
        brand.setLetterSpacing(0.18f);
        toolbar.addView(brand, new LinearLayout.LayoutParams(0, -2, 1));
        Button refresh = button(getString(R.string.refresh), false);
        refresh.setContentDescription(getString(R.string.refresh_description));
        refresh.setOnClickListener(view -> {
            if (discovery != null) discovery.refresh();
        });
        toolbar.addView(refresh, new LinearLayout.LayoutParams(-2, -2));
        page.addView(toolbar);
        TextView title = text(getString(R.string.nearby_devices), 30, PRIMARY, true);
        if (Build.VERSION.SDK_INT >= 28) title.setAccessibilityHeading(true);
        add(page, title, 12);
        add(page, text(getString(R.string.discovery_intro), 16, SECONDARY, false), 8);

        LinearLayout network = column();
        network.setPadding(dp(16), dp(14), dp(16), dp(14));
        network.setBackground(surface(CARD, 16));
        add(page, network, 20);
        network.addView(label(getString(R.string.network_discovery)));
        LinearLayout scanRow = new LinearLayout(this);
        scanRow.setGravity(Gravity.CENTER_VERTICAL);
        progress = new ProgressBar(this);
        progress.setIndeterminateTintList(ColorStateList.valueOf(ACCENT));
        LinearLayout.LayoutParams spinnerParams = new LinearLayout.LayoutParams(dp(24), dp(24));
        spinnerParams.setMarginEnd(dp(12));
        scanRow.addView(progress, spinnerParams);
        statusTitle = text("", 18, PRIMARY, true);
        scanRow.addView(statusTitle, new LinearLayout.LayoutParams(0, -2, 1));
        add(network, scanRow, 12);
        statusText = text("", 15, SECONDARY, false);
        statusText.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        add(network, statusText, 8);

        LinearLayout section = new LinearLayout(this);
        section.setGravity(Gravity.CENTER_VERTICAL);
        section.addView(label(getString(R.string.devices_label)), new LinearLayout.LayoutParams(0, -2, 1));
        count = text("", 14, SECONDARY, false);
        section.addView(count);
        add(page, section, 20);
        devices = column();
        add(page, devices, 12);
        add(page, text(getString(R.string.identity_notice), 13, SECONDARY, false), 24);
        setContentView(root);
        root.requestApplyInsets();
        render(Collections.emptyList(), getString(R.string.discovery_ready), false);
    }

    @Override
    protected void onStart() {
        super.onStart();
        discovery = new Discovery(this, this::render);
        discovery.start();
    }

    @Override
    protected void onStop() {
        if (discovery != null) {
            discovery.stop();
            discovery = null;
        }
        super.onStop();
    }

    /** Also usable by UI tests after create(), without starting network discovery. */
    void render(List<LeapDevice> found, String status, boolean scanning) {
        progress.setVisibility(scanning ? View.VISIBLE : View.GONE);
        statusTitle.setText(scanning ? R.string.searching : R.string.discovery_status);
        statusText.setText(status == null || status.trim().isEmpty()
                ? getString(R.string.discovery_ready) : status);
        count.setText(getResources().getQuantityString(R.plurals.device_count, found.size(), found.size()));
        devices.removeAllViews();
        if (found.isEmpty()) {
            LinearLayout empty = column();
            empty.setPadding(dp(20), dp(24), dp(20), dp(24));
            empty.setBackground(surface(CARD, 16));
            empty.addView(text(getString(scanning ? R.string.empty_search_title : R.string.empty_title),
                    20, PRIMARY, true));
            add(empty, text(getString(scanning ? R.string.empty_search_body : R.string.empty_body),
                    15, SECONDARY, false), 10);
            devices.addView(empty, new LinearLayout.LayoutParams(-1, -2));
        } else {
            for (LeapDevice device : found) add(devices, deviceCard(device), devices.getChildCount() == 0 ? 0 : 12);
        }
    }

    private LinearLayout deviceCard(LeapDevice device) {
        LinearLayout card = column();
        card.setPadding(dp(16), dp(16), dp(16), dp(16));
        card.setBackground(surface(CARD, 16));
        TextView name = text(device.name == null || device.name.isEmpty()
                ? getString(R.string.service_unnamed) : device.name, 21, PRIMARY, true);
        if (Build.VERSION.SDK_INT >= 28) name.setAccessibilityHeading(true);
        card.addView(name);
        add(card, label(getString(R.string.hostname_label)), 12);
        TextView hostname = text(device.hostname == null || device.hostname.isEmpty()
                ? getString(R.string.hostname_unavailable) : device.hostname, 16, PRIMARY, false);
        hostname.setTextIsSelectable(true);
        add(card, hostname, 6);
        add(card, label(getString(R.string.addresses_label, device.port)), 12);
        if (device.addresses.isEmpty()) {
            add(card, text(getString(R.string.addresses_unavailable), 15, SECONDARY, false), 8);
        }
        for (String address : device.addresses) {
            TextView ip = text(address, 19, PRIMARY, false);
            ip.setTypeface(Typeface.MONOSPACE);
            ip.setTextIsSelectable(true);
            add(card, ip, 6);
            // Stack controls at large font sizes to preserve readable 48dp targets.
            LinearLayout actions = new LinearLayout(this);
            boolean stacked = getResources().getConfiguration().fontScale > 1.3f;
            actions.setOrientation(stacked ? LinearLayout.VERTICAL : LinearLayout.HORIZONTAL);
            Button open = button(getString(R.string.open_browser), true);
            String url = new Uri.Builder().scheme("http")
                    .encodedAuthority(address + ":" + device.port).path("/").build().toString();
            open.setContentDescription(getString(R.string.open_description, url));
            open.setOnClickListener(view -> openBrowser(url));
            actions.addView(open, stacked ? new LinearLayout.LayoutParams(-1, -2)
                    : new LinearLayout.LayoutParams(0, -2, 1));
            Button copy = button(getString(R.string.copy_address), false);
            copy.setContentDescription(getString(R.string.copy_description, address));
            copy.setOnClickListener(view -> copyAddress(address));
            LinearLayout.LayoutParams copyParams = stacked ? new LinearLayout.LayoutParams(-1, -2)
                    : new LinearLayout.LayoutParams(0, -2, 1);
            if (stacked) copyParams.topMargin = dp(4);
            else copyParams.setMarginStart(dp(8));
            actions.addView(copy, copyParams);
            add(card, actions, 8);
        }
        return card;
    }

    private void copyAddress(String address) {
        ClipboardManager clipboard = getSystemService(ClipboardManager.class);
        if (clipboard == null) {
            Toast.makeText(this, R.string.copy_failed, Toast.LENGTH_SHORT).show();
            return;
        }
        clipboard.setPrimaryClip(ClipData.newPlainText(getString(R.string.address_clip_label), address));
        // Android 13+ already displays its own clipboard confirmation.
        if (Build.VERSION.SDK_INT < 33) Toast.makeText(this, R.string.address_copied, Toast.LENGTH_SHORT).show();
    }

    private void openBrowser(String url) {
        try {
            Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse(url));
            intent.addCategory(Intent.CATEGORY_BROWSABLE);
            startActivity(intent);
        } catch (ActivityNotFoundException | SecurityException exception) {
            Toast.makeText(this, R.string.browser_unavailable, Toast.LENGTH_LONG).show();
        }
    }

    private LinearLayout column() {
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        return layout;
    }

    private TextView text(String value, int size, int color, boolean bold) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(size);
        view.setTextColor(color);
        view.setFontFeatureSettings("kern");
        view.setGravity(Gravity.START);
        view.setLineSpacing(dp(2), 1f);
        if (bold) view.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        return view;
    }

    private TextView label(String value) {
        TextView label = text(value, 12, SECONDARY, true);
        label.setLetterSpacing(0.08f);
        return label;
    }

    private Button button(String value, boolean filled) {
        Button button = new Button(this);
        button.setText(value);
        button.setTextSize(15);
        button.setAllCaps(false);
        button.setTextColor(ACCENT);
        button.setMinHeight(dp(48));
        button.setMinimumHeight(dp(48));
        button.setPadding(dp(16), dp(10), dp(16), dp(10));
        button.setBackground(new RippleDrawable(ColorStateList.valueOf(0x3393bbe0),
                surface(filled ? Color.rgb(56, 73, 92) : Color.TRANSPARENT, 10),
                surface(Color.WHITE, 10)));
        return button;
    }

    private GradientDrawable surface(int color, int radius) {
        GradientDrawable drawable = new GradientDrawable();
        drawable.setColor(color);
        drawable.setCornerRadius(dp(radius));
        return drawable;
    }

    private void add(LinearLayout parent, View child, int topMargin) {
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, -2);
        params.topMargin = dp(topMargin);
        parent.addView(child, params);
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }
}
