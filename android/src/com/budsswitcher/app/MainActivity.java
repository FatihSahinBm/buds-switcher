package com.budsswitcher.app;

import android.Manifest;
import android.app.Activity;
import android.bluetooth.BluetoothA2dp;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothClass;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothHeadset;
import android.bluetooth.BluetoothProfile;
import android.bluetooth.le.BluetoothLeScanner;
import android.bluetooth.le.ScanCallback;
import android.bluetooth.le.ScanRecord;
import android.bluetooth.le.ScanResult;
import android.bluetooth.le.ScanSettings;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelUuid;
import android.provider.Settings;
import android.text.InputType;
import android.util.SparseArray;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.Window;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.io.BufferedReader;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.lang.reflect.Method;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

public class MainActivity extends Activity {

    private static final int REQ_BT_PERM = 1001;
    private static final String PREFS = "buds_switcher_prefs";
    private static final ParcelUuid FAST_PAIR_UUID =
            ParcelUuid.fromString("0000FE2C-0000-1000-8000-00805F9B34FB");

    private final ExecutorService executor = Executors.newSingleThreadExecutor();
    private final Handler mainHandler = new Handler(Looper.getMainLooper());

    private BluetoothAdapter btAdapter;
    private BluetoothA2dp a2dpProxy;
    private BluetoothHeadset hfpProxy;
    private BluetoothLeScanner leScanner;
    private boolean scanning = false;
    private final List<BluetoothDevice> pairedAudio = new ArrayList<>();
    private int selectedIdx = 0;

    private Integer batLeft = null;
    private Integer batRight = null;
    private Integer batCase = null;
    private boolean chgLeft = false;
    private boolean chgRight = false;
    private boolean chgCase = false;

    private TextView txtDeviceName;
    private TextView txtStatus;
    private TextView txtBatLeft;
    private TextView txtBatRight;
    private TextView txtBatCase;
    private TextView txtPcStatus;
    private EditText edtIp;
    private EditText edtPort;
    private EditText edtToken;

    private final ScanCallback bleCallback = new ScanCallback() {
        @Override
        public void onScanResult(int callbackType, ScanResult result) {
            if (result == null || result.getRssi() < -74) return;
            ScanRecord rec = result.getScanRecord();
            if (rec == null) return;

            boolean updated = false;
            // 1) Google Fast Pair (0xFE2C: Redmi Buds, Pixel, JBL, Sony, OnePlus vb.)
            byte[] fp = rec.getServiceData(FAST_PAIR_UUID);
            if (fp != null && parseFastPair(fp)) {
                updated = true;
            }
            // 2) Apple AirPods / Beats (0x004C) ve Xiaomi (0x038F)
            SparseArray<byte[]> mfd = rec.getManufacturerSpecificData();
            if (!updated && mfd != null) {
                byte[] apple = mfd.get(0x004C);
                if (apple != null && parseAirPods(apple)) {
                    updated = true;
                }
                byte[] xiaomi = mfd.get(0x038F);
                if (!updated && xiaomi != null && parseFastPair(xiaomi)) {
                    updated = true;
                }
            }
            if (updated) {
                mainHandler.post(() -> updateBatteryCards());
            }
        }
    };

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);

        Window w = getWindow();
        w.setStatusBarColor(Color.parseColor("#0B0E14"));
        w.setNavigationBarColor(Color.parseColor("#0B0E14"));

        btAdapter = BluetoothAdapter.getDefaultAdapter();
        setContentView(buildUi());
        loadPrefs();
        ensureBtPermissionsAndInit();
    }

    @Override
    protected void onResume() {
        super.onResume();
        refreshLocalBatteryMetadata();
        startBleBatteryScan();
    }

    @Override
    protected void onPause() {
        super.onPause();
        stopBleBatteryScan();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        stopBleBatteryScan();
        if (btAdapter != null) {
            if (a2dpProxy != null) {
                btAdapter.closeProfileProxy(BluetoothProfile.A2DP, a2dpProxy);
            }
            if (hfpProxy != null) {
                btAdapter.closeProfileProxy(BluetoothProfile.HEADSET, hfpProxy);
            }
        }
        executor.shutdownNow();
    }

    private int dp(int v) {
        return (int) TypedValue.applyDimension(
                TypedValue.COMPLEX_UNIT_DIP, v, getResources().getDisplayMetrics());
    }

    private GradientDrawable roundedBox(int fillColor, int strokeColor, int radiusDp) {
        GradientDrawable gd = new GradientDrawable();
        gd.setColor(fillColor);
        gd.setCornerRadius(dp(radiusDp));
        gd.setStroke(dp(1), strokeColor);
        return gd;
    }

    private LinearLayout makeBatteryTile(String title, TextView[] outValueHolder) {
        LinearLayout tile = new LinearLayout(this);
        tile.setOrientation(LinearLayout.VERTICAL);
        tile.setGravity(Gravity.CENTER);
        tile.setPadding(dp(8), dp(10), dp(8), dp(10));
        tile.setBackground(roundedBox(Color.parseColor("#0F1420"), Color.parseColor("#24FFFFFF"), 14));

        TextView lbl = new TextView(this);
        lbl.setText(title);
        lbl.setTextColor(Color.parseColor("#94A3B8"));
        lbl.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        lbl.setGravity(Gravity.CENTER);
        tile.addView(lbl);

        TextView val = new TextView(this);
        val.setText("--");
        val.setTextColor(Color.parseColor("#E2E8F0"));
        val.setTextSize(TypedValue.COMPLEX_UNIT_SP, 16);
        val.setTypeface(Typeface.DEFAULT_BOLD);
        val.setGravity(Gravity.CENTER);
        val.setPadding(0, dp(3), 0, 0);
        tile.addView(val);
        outValueHolder[0] = val;
        return tile;
    }

    private View buildUi() {
        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(Color.parseColor("#0B0E14"));
        scroll.setFillViewport(true);

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(dp(20), dp(28), dp(20), dp(28));
        scroll.addView(root);

        // Başlık
        TextView header = new TextView(this);
        header.setText("Buds Switcher");
        header.setTextColor(Color.parseColor("#F8FAFC"));
        header.setTextSize(TypedValue.COMPLEX_UNIT_SP, 24);
        header.setTypeface(Typeface.DEFAULT_BOLD);
        root.addView(header);

        TextView sub = new TextView(this);
        sub.setText("Windows ↔ Android Tek Dokunuşla Bluetooth Geçişi");
        sub.setTextColor(Color.parseColor("#94A3B8"));
        sub.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        sub.setPadding(0, dp(4), 0, dp(18));
        root.addView(sub);

        // Kulaklık ve Sol / Sağ / Kutu Şarj Kartı
        LinearLayout devCard = new LinearLayout(this);
        devCard.setOrientation(LinearLayout.VERTICAL);
        devCard.setBackground(roundedBox(Color.parseColor("#161B26"), Color.parseColor("#28FFFFFF"), 20));
        devCard.setPadding(dp(18), dp(16), dp(18), dp(16));
        LinearLayout.LayoutParams cardLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        cardLp.bottomMargin = dp(16);
        root.addView(devCard, cardLp);

        TextView lblDev = new TextView(this);
        lblDev.setText("SEÇİLİ BLUETOOTH KULAKLIK");
        lblDev.setTextColor(Color.parseColor("#64748B"));
        lblDev.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        lblDev.setTypeface(Typeface.DEFAULT_BOLD);
        devCard.addView(lblDev);

        txtDeviceName = new TextView(this);
        txtDeviceName.setText("Kulaklık taranıyor...");
        txtDeviceName.setTextColor(Color.parseColor("#F8FAFC"));
        txtDeviceName.setTextSize(TypedValue.COMPLEX_UNIT_SP, 18);
        txtDeviceName.setTypeface(Typeface.DEFAULT_BOLD);
        txtDeviceName.setPadding(0, dp(6), 0, dp(4));
        devCard.addView(txtDeviceName);

        txtStatus = new TextView(this);
        txtStatus.setText("Hazır");
        txtStatus.setTextColor(Color.parseColor("#34D399"));
        txtStatus.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        txtStatus.setPadding(0, 0, 0, dp(12));
        devCard.addView(txtStatus);

        // Sol / Sağ / Kutu Şarj Göstergesi (3 kutucuk)
        LinearLayout batRow = new LinearLayout(this);
        batRow.setOrientation(LinearLayout.HORIZONTAL);
        LinearLayout.LayoutParams batRowLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT);
        batRowLp.bottomMargin = dp(14);
        devCard.addView(batRow, batRowLp);

        TextView[] hL = new TextView[1];
        TextView[] hR = new TextView[1];
        TextView[] hC = new TextView[1];
        LinearLayout tileL = makeBatteryTile("Sol Tek (L)", hL);
        LinearLayout tileR = makeBatteryTile("Sağ Tek (R)", hR);
        LinearLayout tileC = makeBatteryTile("Kutu (K)", hC);
        txtBatLeft = hL[0];
        txtBatRight = hR[0];
        txtBatCase = hC[0];

        LinearLayout.LayoutParams tLp1 = new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
        tLp1.rightMargin = dp(8);
        batRow.addView(tileL, tLp1);
        LinearLayout.LayoutParams tLp2 = new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
        tLp2.rightMargin = dp(8);
        batRow.addView(tileR, tLp2);
        LinearLayout.LayoutParams tLp3 = new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f);
        batRow.addView(tileC, tLp3);

        LinearLayout devBtnRow = new LinearLayout(this);
        devBtnRow.setOrientation(LinearLayout.HORIZONTAL);
        devCard.addView(devBtnRow);

        Button btnCycle = makePillButton("Kulaklık Değiş", "#242B3D", "#38FFFFFF", "#E2E8F0");
        btnCycle.setOnClickListener(v -> cycleSelectedDevice());
        LinearLayout.LayoutParams halfLp = new LinearLayout.LayoutParams(0, dp(42), 1f);
        halfLp.rightMargin = dp(8);
        devBtnRow.addView(btnCycle, halfLp);

        Button btnBtSettings = makePillButton("BT Ayarları", "#242B3D", "#38FFFFFF", "#E2E8F0");
        btnBtSettings.setOnClickListener(v -> startActivity(new Intent(Settings.ACTION_BLUETOOTH_SETTINGS)));
        LinearLayout.LayoutParams halfLp2 = new LinearLayout.LayoutParams(0, dp(42), 1f);
        devBtnRow.addView(btnBtSettings, halfLp2);

        // Ana Geçiş Butonları
        Button btnToPhone = makePillButton(
                "Telefona Geç  (PC'den Kes → Bağlan)",
                "#2563EB", "#60A5FA", "#FFFFFF");
        btnToPhone.setOnClickListener(v -> switchToPhone());
        LinearLayout.LayoutParams bigBtnLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(52));
        bigBtnLp.bottomMargin = dp(12);
        root.addView(btnToPhone, bigBtnLp);

        Button btnToPc = makePillButton(
                "Bilgisayara Geri Ver  (Telefondan Kes → PC)",
                "#1E293B", "#475569", "#F1F5F9");
        btnToPc.setOnClickListener(v -> switchToPc());
        root.addView(btnToPc, bigBtnLp);

        Button btnMultipoint = makePillButton(
                "PC Sanal Multipoint Aç / Kapat (PC + Telefon)",
                "#059669", "#34D399", "#FFFFFF");
        btnMultipoint.setOnClickListener(v -> togglePcMultipoint());
        LinearLayout.LayoutParams mpLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(52));
        mpLp.bottomMargin = dp(18);
        root.addView(btnMultipoint, mpLp);

        // PC Bağlantı Kartı
        LinearLayout pcCard = new LinearLayout(this);
        pcCard.setOrientation(LinearLayout.VERTICAL);
        pcCard.setBackground(roundedBox(Color.parseColor("#161B26"), Color.parseColor("#24FFFFFF"), 20));
        pcCard.setPadding(dp(18), dp(16), dp(18), dp(16));
        root.addView(pcCard);

        TextView lblPc = new TextView(this);
        lblPc.setText("WINDOWS PC BAĞLANTISI (AYNI WI-FI)");
        lblPc.setTextColor(Color.parseColor("#64748B"));
        lblPc.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        lblPc.setTypeface(Typeface.DEFAULT_BOLD);
        pcCard.addView(lblPc);

        txtPcStatus = new TextView(this);
        txtPcStatus.setText("PC IP adresini Windows uygulamasındaki Ayarlar altından görebilirsiniz.");
        txtPcStatus.setTextColor(Color.parseColor("#94A3B8"));
        txtPcStatus.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        txtPcStatus.setPadding(0, dp(4), 0, dp(10));
        pcCard.addView(txtPcStatus);

        edtIp = makeInput("PC IP Adresi (örn: 192.168.1.42)", InputType.TYPE_CLASS_TEXT);
        pcCard.addView(edtIp, inputLp());

        edtPort = makeInput("Port (varsayılan: 18765)", InputType.TYPE_CLASS_NUMBER);
        pcCard.addView(edtPort, inputLp());

        edtToken = makeInput("Token (varsayılan: buds-switcher-2026)", InputType.TYPE_CLASS_TEXT);
        pcCard.addView(edtToken, inputLp());

        Button btnCheck = makePillButton("Kaydet ve PC Durumunu Kontrol Et", "#1E293B", "#3B82F6", "#93C5FD");
        btnCheck.setOnClickListener(v -> {
            savePrefs();
            checkPcStatus();
        });
        LinearLayout.LayoutParams chkLp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(44));
        chkLp.topMargin = dp(4);
        pcCard.addView(btnCheck, chkLp);

        return scroll;
    }

    private LinearLayout.LayoutParams inputLp() {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, dp(44));
        lp.bottomMargin = dp(8);
        return lp;
    }

    private EditText makeInput(String hint, int inputType) {
        EditText et = new EditText(this);
        et.setHint(hint);
        et.setHintTextColor(Color.parseColor("#64748B"));
        et.setTextColor(Color.parseColor("#F8FAFC"));
        et.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f);
        et.setInputType(inputType);
        et.setSingleLine(true);
        et.setPadding(dp(12), dp(8), dp(12), dp(8));
        et.setBackground(roundedBox(Color.parseColor("#0F131C"), Color.parseColor("#30FFFFFF"), 12));
        return et;
    }

    private Button makePillButton(String text, String bgHex, String borderHex, String txtHex) {
        Button b = new Button(this);
        b.setText(text);
        b.setAllCaps(false);
        b.setTextColor(Color.parseColor(txtHex));
        b.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13.5f);
        b.setTypeface(Typeface.DEFAULT_BOLD);
        b.setGravity(Gravity.CENTER);
        b.setBackground(roundedBox(Color.parseColor(bgHex), Color.parseColor(borderHex), 14));
        return b;
    }

    private void loadPrefs() {
        SharedPreferences sp = getSharedPreferences(PREFS, MODE_PRIVATE);
        edtIp.setText(sp.getString("pc_ip", ""));
        edtPort.setText(sp.getString("pc_port", "18765"));
        edtToken.setText(sp.getString("pc_token", "buds-switcher-2026"));
    }

    private void savePrefs() {
        SharedPreferences.Editor ed = getSharedPreferences(PREFS, MODE_PRIVATE).edit();
        ed.putString("pc_ip", edtIp.getText().toString().trim());
        ed.putString("pc_port", edtPort.getText().toString().trim());
        ed.putString("pc_token", edtToken.getText().toString().trim());
        BluetoothDevice sel = getSelectedDevice();
        if (sel != null) {
            ed.putString("buds_mac", sel.getAddress());
        }
        ed.apply();
    }

    private void ensureBtPermissionsAndInit() {
        if (Build.VERSION.SDK_INT >= 31) {
            List<String> needed = new ArrayList<>();
            if (checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT) != PackageManager.PERMISSION_GRANTED) {
                needed.add(Manifest.permission.BLUETOOTH_CONNECT);
            }
            if (checkSelfPermission(Manifest.permission.BLUETOOTH_SCAN) != PackageManager.PERMISSION_GRANTED) {
                needed.add(Manifest.permission.BLUETOOTH_SCAN);
            }
            if (!needed.isEmpty()) {
                requestPermissions(needed.toArray(new String[0]), REQ_BT_PERM);
                return;
            }
        }
        initBluetooth();
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        if (requestCode == REQ_BT_PERM) {
            boolean hasConnect = Build.VERSION.SDK_INT < 31 ||
                    checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT) == PackageManager.PERMISSION_GRANTED;
            if (hasConnect) {
                initBluetooth();
                startBleBatteryScan();
            } else {
                txtDeviceName.setText("Bluetooth izni gerekli");
                txtStatus.setText("Ayarlardan Yakındaki Cihazlar iznini verin");
            }
        }
    }

    private void initBluetooth() {
        if (btAdapter == null) {
            txtDeviceName.setText("Bluetooth bulunamadı");
            return;
        }
        btAdapter.getProfileProxy(this, new BluetoothProfile.ServiceListener() {
            @Override
            public void onServiceConnected(int profile, BluetoothProfile proxy) {
                if (profile == BluetoothProfile.A2DP) a2dpProxy = (BluetoothA2dp) proxy;
            }

            @Override
            public void onServiceDisconnected(int profile) {
                if (profile == BluetoothProfile.A2DP) a2dpProxy = null;
            }
        }, BluetoothProfile.A2DP);

        btAdapter.getProfileProxy(this, new BluetoothProfile.ServiceListener() {
            @Override
            public void onServiceConnected(int profile, BluetoothProfile proxy) {
                if (profile == BluetoothProfile.HEADSET) hfpProxy = (BluetoothHeadset) proxy;
            }

            @Override
            public void onServiceDisconnected(int profile) {
                if (profile == BluetoothProfile.HEADSET) hfpProxy = null;
            }
        }, BluetoothProfile.HEADSET);

        refreshPairedDevices();
        startBleBatteryScan();
    }

    private void startBleBatteryScan() {
        if (scanning || btAdapter == null || !btAdapter.isEnabled()) return;
        if (Build.VERSION.SDK_INT >= 31 &&
                checkSelfPermission(Manifest.permission.BLUETOOTH_SCAN) != PackageManager.PERMISSION_GRANTED) {
            return;
        }
        try {
            leScanner = btAdapter.getBluetoothLeScanner();
            if (leScanner != null) {
                ScanSettings settings = new ScanSettings.Builder()
                        .setScanMode(ScanSettings.SCAN_MODE_LOW_POWER)
                        .build();
                leScanner.startScan(null, settings, bleCallback);
                scanning = true;
            }
        } catch (Exception ignored) {}
    }

    private void stopBleBatteryScan() {
        if (!scanning || leScanner == null) return;
        try {
            leScanner.stopScan(bleCallback);
        } catch (Exception ignored) {}
        scanning = false;
    }

    private boolean parseFastPair(byte[] data) {
        if (data.length < 4) return false;
        for (int i = 0; i <= data.length - 4; i++) {
            int tag = data[i] & 0xFF;
            if (tag == 0x33 || tag == 0x34) {
                int l = data[i + 1] & 0xFF;
                int r = data[i + 2] & 0xFF;
                int c = data[i + 3] & 0xFF;
                int lv = l & 0x7F;
                int rv = r & 0x7F;
                int cv = c & 0x7F;
                if ((lv <= 100 || lv == 0x7F) && (rv <= 100 || rv == 0x7F) && (cv <= 100 || cv == 0x7F)) {
                    if (lv <= 100) { batLeft = lv; chgLeft = (l & 0x80) != 0; }
                    if (rv <= 100) { batRight = rv; chgRight = (r & 0x80) != 0; }
                    if (cv <= 100) { batCase = cv; chgCase = (c & 0x80) != 0; }
                    return lv <= 100 || rv <= 100 || cv <= 100;
                }
            }
        }
        return false;
    }

    private boolean parseAirPods(byte[] data) {
        if (data.length < 25 || (data[0] & 0xFF) != 0x07 || (data[1] & 0xFF) < 0x19) return false;
        boolean flip = (data[5] & 0x20) == 0;
        int buds = data[6] & 0xFF;
        int caseByte = data[7] & 0xFF;
        int hi = (buds >> 4) & 0x0F;
        int lo = buds & 0x0F;
        int ln = flip ? lo : hi;
        int rn = flip ? hi : lo;
        int cn = caseByte & 0x0F;
        int chg = (caseByte >> 4) & 0x0F;
        boolean any = false;
        if (ln <= 14) { batLeft = (ln >= 10) ? 100 : ln * 10; chgLeft = ((chg & (flip ? 1 : 2)) != 0); any = true; }
        if (rn <= 14) { batRight = (rn >= 10) ? 100 : rn * 10; chgRight = ((chg & (flip ? 2 : 1)) != 0); any = true; }
        if (cn <= 14) { batCase = (cn >= 10) ? 100 : cn * 10; chgCase = ((chg & 4) != 0); any = true; }
        return any;
    }

    private void refreshLocalBatteryMetadata() {
        BluetoothDevice dev = getSelectedDevice();
        if (dev == null) return;
        try {
            Method getMeta = dev.getClass().getMethod("getMetadata", int.class);
            Integer l = parseMetaInt((byte[]) getMeta.invoke(dev, 10)); // METADATA_UNTETHERED_LEFT_BATTERY
            Integer r = parseMetaInt((byte[]) getMeta.invoke(dev, 11)); // METADATA_UNTETHERED_RIGHT_BATTERY
            Integer c = parseMetaInt((byte[]) getMeta.invoke(dev, 12)); // METADATA_UNTETHERED_CASE_BATTERY
            if (l != null) batLeft = l;
            if (r != null) batRight = r;
            if (c != null) batCase = c;
        } catch (Exception ignored) {}

        if (batLeft == null && batRight == null) {
            try {
                Method getBat = dev.getClass().getMethod("getBatteryLevel");
                Object res = getBat.invoke(dev);
                if (res instanceof Integer) {
                    int v = (Integer) res;
                    if (v >= 0 && v <= 100) {
                        batLeft = v;
                        batRight = v;
                    }
                }
            } catch (Exception ignored) {}
        }
        updateBatteryCards();
    }

    private Integer parseMetaInt(byte[] raw) {
        if (raw == null || raw.length == 0) return null;
        try {
            int v = Integer.parseInt(new String(raw, StandardCharsets.UTF_8).trim());
            return (v >= 0 && v <= 100) ? v : null;
        } catch (Exception e) {
            return null;
        }
    }

    private void updateBatteryCards() {
        applyBatText(txtBatLeft, batLeft, chgLeft);
        applyBatText(txtBatRight, batRight, chgRight);
        applyBatText(txtBatCase, batCase, chgCase);
    }

    private void applyBatText(TextView tv, Integer pct, boolean charging) {
        if (tv == null) return;
        if (pct == null) {
            tv.setText("--");
            tv.setTextColor(Color.parseColor("#64748B"));
        } else {
            tv.setText(charging ? ("⚡ %" + pct) : ("%" + pct));
            if (charging) {
                tv.setTextColor(Color.parseColor("#FDE047"));
            } else if (pct <= 20) {
                tv.setTextColor(Color.parseColor("#F87171"));
            } else {
                tv.setTextColor(Color.parseColor("#34D399"));
            }
        }
    }

    private void refreshPairedDevices() {
        pairedAudio.clear();
        if (btAdapter == null) return;
        try {
            Set<BluetoothDevice> bonded = btAdapter.getBondedDevices();
            List<BluetoothDevice> others = new ArrayList<>();
            if (bonded != null) {
                for (BluetoothDevice d : bonded) {
                    BluetoothClass bc = d.getBluetoothClass();
                    if (bc != null && bc.getMajorDeviceClass() == BluetoothClass.Device.Major.AUDIO_VIDEO) {
                        pairedAudio.add(d);
                    } else {
                        others.add(d);
                    }
                }
                if (pairedAudio.isEmpty()) {
                    pairedAudio.addAll(others);
                }
            }
        } catch (SecurityException e) {
            txtStatus.setText("Bluetooth izni eksik");
            return;
        }

        if (pairedAudio.isEmpty()) {
            txtDeviceName.setText("Eşli kulaklık bulunamadı");
            txtStatus.setText("Önce kulaklığı telefonla eşleştirin");
            return;
        }

        String savedMac = getSharedPreferences(PREFS, MODE_PRIVATE).getString("buds_mac", "");
        selectedIdx = 0;
        for (int i = 0; i < pairedAudio.size(); i++) {
            if (pairedAudio.get(i).getAddress().equalsIgnoreCase(savedMac)) {
                selectedIdx = i;
                break;
            }
        }
        updateSelectedDeviceLabel();
    }

    private BluetoothDevice getSelectedDevice() {
        if (pairedAudio.isEmpty() || selectedIdx >= pairedAudio.size()) return null;
        return pairedAudio.get(selectedIdx);
    }

    private void cycleSelectedDevice() {
        if (pairedAudio.isEmpty()) {
            refreshPairedDevices();
            return;
        }
        selectedIdx = (selectedIdx + 1) % pairedAudio.size();
        batLeft = null;
        batRight = null;
        batCase = null;
        savePrefs();
        updateSelectedDeviceLabel();
    }

    private void updateSelectedDeviceLabel() {
        BluetoothDevice d = getSelectedDevice();
        if (d == null) return;
        try {
            String name = d.getName();
            txtDeviceName.setText((name != null && !name.isEmpty()) ? name : d.getAddress());
            txtStatus.setText("MAC: " + d.getAddress());
        } catch (SecurityException ignored) {}
        refreshLocalBatteryMetadata();
    }

    private boolean invokeProfileMethod(Object proxy, String methodName, BluetoothDevice device) {
        if (proxy == null || device == null) return false;
        try {
            Method m = proxy.getClass().getMethod(methodName, BluetoothDevice.class);
            Object res = m.invoke(proxy, device);
            return res instanceof Boolean && (Boolean) res;
        } catch (Exception e) {
            return false;
        }
    }

    private String callPcEndpoint(String path) {
        String ip = edtIp.getText().toString().trim();
        if (ip.isEmpty()) return null;
        String port = edtPort.getText().toString().trim();
        if (port.isEmpty()) port = "18765";
        String token = edtToken.getText().toString().trim();
        if (token.isEmpty()) token = "buds-switcher-2026";

        try {
            URL url = new URL("http://" + ip + ":" + port + path);
            HttpURLConnection conn = (HttpURLConnection) url.openConnection();
            conn.setRequestMethod("POST");
            conn.setConnectTimeout(2500);
            conn.setReadTimeout(3500);
            conn.setRequestProperty("Authorization", "Bearer " + token);
            int code = conn.getResponseCode();
            InputStream is = (code >= 200 && code < 300) ? conn.getInputStream() : conn.getErrorStream();
            StringBuilder sb = new StringBuilder();
            if (is != null) {
                BufferedReader br = new BufferedReader(new InputStreamReader(is));
                String line;
                while ((line = br.readLine()) != null) sb.append(line);
                br.close();
            }
            conn.disconnect();
            return code + ":" + sb;
        } catch (Exception e) {
            return "ERR:" + e.getMessage();
        }
    }

    private Integer extractJsonInt(String json, String key) {
        Matcher m = Pattern.compile("\"" + key + "\"\\s*:\\s*(\\d+)").matcher(json);
        if (m.find()) {
            try {
                int v = Integer.parseInt(m.group(1));
                if (v >= 0 && v <= 100) return v;
            } catch (Exception ignored) {}
        }
        return null;
    }

    private void setStatusUi(String text, String colorHex) {
        mainHandler.post(() -> {
            txtStatus.setText(text);
            txtStatus.setTextColor(Color.parseColor(colorHex));
        });
    }

    private void switchToPhone() {
        savePrefs();
        BluetoothDevice dev = getSelectedDevice();
        if (dev == null) {
            Toast.makeText(this, "Önce eşli kulaklık seçin", Toast.LENGTH_SHORT).show();
            return;
        }
        setStatusUi("PC bağlantısı kesiliyor...", "#FBBF24");
        executor.execute(() -> {
            String pcRes = callPcEndpoint("/disconnect");
            if (pcRes != null && pcRes.startsWith("200:")) {
                try { Thread.sleep(1300); } catch (InterruptedException ignored) {}
            }
            setStatusUi("Telefona bağlanılıyor...", "#60A5FA");
            boolean okA2dp = invokeProfileMethod(a2dpProxy, "connect", dev);
            boolean okHfp = invokeProfileMethod(hfpProxy, "connect", dev);
            if (okA2dp || okHfp) {
                setStatusUi("Telefona bağlantı komutu gönderildi ✓", "#34D399");
                mainHandler.postDelayed(this::refreshLocalBatteryMetadata, 2000);
            } else {
                setStatusUi("PC kesildi • BT menüsünden dokunun", "#93C5FD");
                mainHandler.post(() -> startActivity(new Intent(Settings.ACTION_BLUETOOTH_SETTINGS)));
            }
        });
    }

    private void switchToPc() {
        savePrefs();
        BluetoothDevice dev = getSelectedDevice();
        setStatusUi("Telefondan kesilip PC'ye aktarılıyor...", "#FBBF24");
        executor.execute(() -> {
            if (dev != null) {
                invokeProfileMethod(a2dpProxy, "disconnect", dev);
                invokeProfileMethod(hfpProxy, "disconnect", dev);
                try { Thread.sleep(1000); } catch (InterruptedException ignored) {}
            }
            String pcRes = callPcEndpoint("/connect");
            if (pcRes == null) {
                setStatusUi("Telefondan kesildi (PC IP girilmedi)", "#94A3B8");
            } else if (pcRes.startsWith("200:")) {
                setStatusUi("Bilgisayara bağlandı ✓", "#34D399");
            } else {
                setStatusUi("PC yanıt vermedi: " + pcRes, "#F87171");
            }
        });
    }

    private void togglePcMultipoint() {
        savePrefs();
        if (edtIp.getText().toString().trim().isEmpty()) {
            Toast.makeText(this, "Aşağıdan Windows PC IP adresini girin", Toast.LENGTH_SHORT).show();
            return;
        }
        setStatusUi("PC Sanal Multipoint değiştiriliyor...", "#FBBF24");
        executor.execute(() -> {
            String res = callPcEndpoint("/sink/toggle");
            if (res != null && res.startsWith("200:")) {
                setStatusUi("PC Sanal Multipoint komutu gönderildi ✓", "#34D399");
            } else {
                setStatusUi("PC erişilemedi (Aynı Wi-Fi / Güvenlik Duvarı)", "#F87171");
            }
        });
    }

    private void checkPcStatus() {
        if (edtIp.getText().toString().trim().isEmpty()) {
            txtPcStatus.setText("PC IP adresi boş — yalnızca telefon BT kontrolü çalışır.");
            return;
        }
        txtPcStatus.setText("PC kontrol ediliyor...");
        executor.execute(() -> {
            String res = callPcEndpoint("/status");
            mainHandler.post(() -> {
                if (res != null && res.startsWith("200:")) {
                    txtPcStatus.setText("PC Bağlı ✓  (" + edtIp.getText().toString().trim() + ")");
                    txtPcStatus.setTextColor(Color.parseColor("#34D399"));
                    Integer l = extractJsonInt(res, "left");
                    Integer r = extractJsonInt(res, "right");
                    Integer c = extractJsonInt(res, "case");
                    Integer s = extractJsonInt(res, "battery");
                    if (l != null) batLeft = l;
                    if (r != null) batRight = r;
                    if (c != null) batCase = c;
                    if (batLeft == null && s != null) batLeft = s;
                    if (batRight == null && s != null) batRight = s;
                    updateBatteryCards();
                } else {
                    txtPcStatus.setText("PC'ye ulaşılamadı. Aynı Wi-Fi ve Windows Güvenlik Duvarı portunu kontrol edin.");
                    txtPcStatus.setTextColor(Color.parseColor("#F87171"));
                }
            });
        });
    }
}
