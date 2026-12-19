package com.leanandroid.runner;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Insets;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.Editable;
import android.text.TextWatcher;
import android.util.Log;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.widget.Button;
import android.widget.EditText;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

public class MainActivity extends Activity {
    private EditText editor;
    private TextView status;
    private TextView output;
    private TextView outHeader;
    private File dir;
    private Typeface mono;

    private final Object lock = new Object();
    private volatile boolean dirty = false;
    private volatile Thread worker = null;
    private volatile Process proc = null;
    private volatile String codeSnapshot = "";

    private final Handler ui = new Handler(Looper.getMainLooper());
    private final Runnable debounce = new Runnable() {
        @Override public void run() { requestCompile(); }
    };

    // Lean Live inspired palette
    private static final int BG = 0xFFFFFFFF;
    private static final int SURFACE = 0xFFF6F8FA;
    private static final int BORDER = 0xFFD0D7DE;
    private static final int TEXT = 0xFF24292F;
    private static final int MUTED = 0xFF57606A;
    private static final int ACCENT = 0xFF2563EB;
    private static final int GREEN = 0xFF1A7F37;
    private static final int RED = 0xFFCF222E;
    private static final int AMBER = 0xFF9A6700;

    private static final String[] SYMBOLS = {
        "∀","∃","∃!","→","↔","⇒","⇐","∧","∨","¬","λ","≠","≤","≥","∈","∉","⊆","⊂","⊃",
        "∪","∩","×","·","∑","∏","∫","√","∞","π","ℕ","ℤ","ℝ","ℚ","ℂ","⟨","⟩","‖","⌊","⌋","⌈","⌉",
        "∂","∘","⊢","⊨","∣","∤","≈","≡","≃","≅","⊗","⊕","∅","α","β","γ","δ","ε","ι","σ","τ","φ","ψ","ω",
        "ℵ","≤₀","ℕ₊","ℝ≥0","⁻¹","²","³","⁻","₀","₁","₂","ₙ","ᵢ","⊤","⊥","⟦","⟧"
    };

    private static final String DEFAULT_CODE =
        "import Mathlib\n\n" +
        "#check Real.sin_sq_add_cos_sq\n" +
        "#check Nat.add_comm\n\n" +
        "example (x y : ℝ) : (x + y) ^ 2 = x ^ 2 + 2 * x * y + y ^ 2 := by\n" +
        "  ring\n\n" +
        "#eval (List.range 10).sum\n";

    private GradientDrawable box(int fill, int stroke, int radiusDp) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(fill);
        g.setCornerRadius(dp(radiusDp));
        g.setStroke(dp(1), stroke);
        return g;
    }

    private Button flatButton(String text, int bg, int fg, int stroke) {
        Button b = new Button(this);
        b.setText(text);
        b.setAllCaps(false);
        b.setTypeface(mono, Typeface.BOLD);
        b.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        b.setTextColor(fg);
        b.setBackground(box(bg, stroke, 6));
        b.setPadding(dp(10), 0, dp(10), 0);
        b.setMinWidth(0);
        b.setMinimumWidth(0);
        b.setMinHeight(0);
        b.setMinimumHeight(0);
        b.setStateListAnimator(null);
        b.setFocusable(false);
        return b;
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        getWindow().setStatusBarColor(BG);
        getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR);
        dir = getFilesDir();
        try {
            mono = Typeface.createFromAsset(getAssets(), "fonts/JuliaMono-Regular.ttf");
        } catch (Throwable t) {
            mono = Typeface.MONOSPACE;
        }

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(BG);
        final int pad = dp(10);
        root.setPadding(pad, pad, pad, pad);
        root.setOnApplyWindowInsetsListener(new View.OnApplyWindowInsetsListener() {
            @Override public WindowInsets onApplyWindowInsets(View v, WindowInsets in) {
                Insets bars = in.getInsets(WindowInsets.Type.systemBars());
                v.setPadding(pad, pad + bars.top, pad, pad + bars.bottom);
                return in;
            }
        });

        // ---- top bar: λ Lean Live            status
        LinearLayout top = new LinearLayout(this);
        top.setOrientation(LinearLayout.HORIZONTAL);
        top.setGravity(Gravity.CENTER_VERTICAL);
        top.setPadding(0, dp(2), 0, dp(8));
        TextView logo = new TextView(this);
        logo.setText("λ");
        logo.setTypeface(mono, Typeface.BOLD);
        logo.setTextSize(TypedValue.COMPLEX_UNIT_SP, 24);
        logo.setTextColor(ACCENT);
        logo.setPadding(0, 0, dp(6), 0);
        top.addView(logo);
        TextView title = new TextView(this);
        title.setText("Lean Live");
        title.setTypeface(mono, Typeface.BOLD);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 17);
        title.setTextColor(TEXT);
        top.addView(title, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1.0f));
        status = new TextView(this);
        status.setTypeface(mono, Typeface.BOLD);
        status.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        status.setTextColor(MUTED);
        status.setText("就绪");
        status.setGravity(Gravity.END);
        top.addView(status);
        root.addView(top, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        // ---- editor card
        LinearLayout editorCard = new LinearLayout(this);
        editorCard.setOrientation(LinearLayout.VERTICAL);
        editorCard.setBackground(box(BG, BORDER, 8));
        editorCard.setPadding(dp(8), dp(6), dp(8), dp(6));
        ScrollView editorScroll = new ScrollView(this);
        editorScroll.setFillViewport(true);
        editor = new EditText(this);
        editor.setTypeface(mono);
        editor.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        editor.setTextColor(TEXT);
        editor.setGravity(Gravity.TOP | Gravity.START);
        editor.setSingleLine(false);
        editor.setHorizontallyScrolling(false);
        editor.setPadding(0, 0, 0, 0);
        editor.setBackgroundColor(0x00000000);
        editor.setLineSpacing(0, 1.12f);
        editor.setKeepScreenOn(true);
        editor.setText(DEFAULT_CODE);
        editorScroll.addView(editor, new ScrollView.LayoutParams(
                ScrollView.LayoutParams.MATCH_PARENT, ScrollView.LayoutParams.WRAP_CONTENT));
        editorCard.addView(editorScroll, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1.0f));
        root.addView(editorCard, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 3.0f));

        // ---- symbol chips
        HorizontalScrollView bar = new HorizontalScrollView(this);
        bar.setHorizontalScrollBarEnabled(false);
        bar.setPadding(0, dp(6), 0, dp(2));
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        for (final String sym : SYMBOLS) {
            TextView chip = new TextView(this);
            chip.setText(sym);
            chip.setTypeface(mono);
            chip.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
            chip.setTextColor(TEXT);
            chip.setGravity(Gravity.CENTER);
            chip.setBackground(box(SURFACE, BORDER, 6));
            chip.setPadding(dp(9), dp(4), dp(9), dp(4));
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT);
            lp.setMargins(dp(2), 0, dp(2), 0);
            chip.setLayoutParams(lp);
            chip.setFocusable(false);
            chip.setOnClickListener(new View.OnClickListener() {
                @Override public void onClick(View v) { insertSymbol(sym); }
            });
            row.addView(chip);
        }
        bar.addView(row);
        root.addView(bar, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        // ---- action row
        LinearLayout btnRow = new LinearLayout(this);
        btnRow.setOrientation(LinearLayout.HORIZONTAL);
        btnRow.setPadding(0, dp(6), 0, dp(6));
        Button runBtn = flatButton("▶ 运行", GREEN, 0xFFFFFFFF, GREEN);
        runBtn.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) { requestCompile(); }
        });
        Button clearBtn = flatButton("清空", SURFACE, TEXT, BORDER);
        clearBtn.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) { editor.setText(""); }
        });
        Button sampleBtn = flatButton("示例", SURFACE, TEXT, BORDER);
        sampleBtn.setOnClickListener(new View.OnClickListener() {
            @Override public void onClick(View v) { editor.setText(DEFAULT_CODE); }
        });
        LinearLayout.LayoutParams lpRun = new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1.4f);
        lpRun.setMargins(0, 0, dp(6), 0);
        LinearLayout.LayoutParams lpB = new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1.0f);
        lpB.setMargins(0, 0, dp(6), 0);
        btnRow.addView(runBtn, lpRun);
        btnRow.addView(clearBtn, lpB);
        btnRow.addView(sampleBtn, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1.0f));
        root.addView(btnRow, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, LinearLayout.LayoutParams.WRAP_CONTENT));

        // ---- output card with header
        LinearLayout outCard = new LinearLayout(this);
        outCard.setOrientation(LinearLayout.VERTICAL);
        outCard.setBackground(box(SURFACE, BORDER, 8));
        outHeader = new TextView(this);
        outHeader.setTypeface(mono, Typeface.BOLD);
        outHeader.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        outHeader.setTextColor(MUTED);
        outHeader.setText("消息");
        outHeader.setPadding(dp(8), dp(6), dp(8), dp(4));
        outCard.addView(outHeader);
        ScrollView outScroll = new ScrollView(this);
        output = new TextView(this);
        output.setTypeface(mono);
        output.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        output.setTextColor(TEXT);
        output.setTextIsSelectable(true);
        output.setLineSpacing(0, 1.1f);
        output.setPadding(dp(8), 0, dp(8), dp(8));
        output.setText("修改代码后自动编译（Lean Live 风格实时反馈）。\n");
        outScroll.addView(output, new ScrollView.LayoutParams(
                ScrollView.LayoutParams.MATCH_PARENT, ScrollView.LayoutParams.WRAP_CONTENT));
        outCard.addView(outScroll, new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 1.0f));
        LinearLayout.LayoutParams lpOut = new LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT, 0, 2.0f);
        root.addView(outCard, lpOut);

        setContentView(root);

        editor.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int a, int b, int c) {}
            @Override public void onTextChanged(CharSequence s, int a, int b, int c) {}
            @Override public void afterTextChanged(Editable s) {
                codeSnapshot = s.toString();
                ui.removeCallbacks(debounce);
                ui.postDelayed(debounce, 1200);
            }
        });
        codeSnapshot = editor.getText().toString();
        ui.postDelayed(debounce, 600);
        Log.i("LeanRunner", "activity created, autorun=" + getIntent().getBooleanExtra("autorun", false));
    }

    private int dp(int v) {
        return (int) (getResources().getDisplayMetrics().density * v);
    }

    private void insertSymbol(String sym) {
        int s = Math.max(0, editor.getSelectionStart());
        int e = Math.max(0, editor.getSelectionEnd());
        int a = Math.min(s, e), b = Math.max(s, e);
        Editable ed = editor.getText();
        if (a > ed.length()) a = ed.length();
        if (b > ed.length()) b = ed.length();
        ed.replace(a, b, sym);
        editor.setSelection(Math.min(ed.length(), a + sym.length()));
    }

    private void setStatus(final String s, final int color) {
        ui.post(new Runnable() {
            @Override public void run() {
                status.setText(s);
                status.setTextColor(color);
            }
        });
    }

    private void setOutput(final String s, final String header) {
        ui.post(new Runnable() {
            @Override public void run() {
                output.setText(s);
                outHeader.setText(header);
            }
        });
    }

    private void requestCompile() {
        synchronized (lock) {
            dirty = true;
            if (worker == null) {
                worker = new Thread(new Runnable() {
                    @Override public void run() { workerLoop(); }
                }, "lean-worker");
                worker.start();
            }
        }
    }

    private void workerLoop() {
        while (true) {
            boolean run;
            synchronized (lock) {
                run = dirty;
                dirty = false;
                if (!run) { worker = null; return; }
            }
            doCompile();
        }
    }

    private File toolchain() { return new File(dir, "toolchain"); }
    private File mathlib() { return new File(dir, "mathlib"); }

    private void extractAssets(String assetRoot, File target) throws Exception {
        String[] list = getAssets().list(assetRoot);
        if (list == null) return;
        target.mkdirs();
        for (String name : list) {
            String ap = assetRoot + "/" + name;
            File f = new File(target, name);
            String[] sub = getAssets().list(ap);
            if (sub != null && sub.length > 0) {
                extractAssets(ap, f);
            } else if (!f.exists() || name.endsWith(".so")) {
                f.getParentFile().mkdirs();
                InputStream in = getAssets().open(ap);
                File tmp = new File(f.getParentFile(), name + ".tmp");
                OutputStream os = new FileOutputStream(tmp);
                byte[] buf = new byte[65536];
                int n;
                while ((n = in.read(buf)) > 0) os.write(buf, 0, n);
                os.close();
                in.close();
                tmp.renameTo(f);
                if ("bin".equals(f.getParentFile().getName())) f.setExecutable(true, false);
            }
        }
    }

    private void prepareMathlib() throws Exception {
        File done = new File(dir, "mathlib/.complete");
        if (done.exists()) return;
        long t0 = System.currentTimeMillis();
        setStatus("准备 mathlib 数据…", AMBER);
        setOutput("首次启动：正在从安装包释放 mathlib4 olean 缓存（约 6.5GB，已复制过的文件会跳过）…\n", "准备中");
        try { startForegroundService(new Intent(MainActivity.this, PrepService.class)); } catch (Throwable tt) { Log.i("LeanRunner", "fgs start failed " + tt); }
        final String apk = getPackageCodePath();
        final List<String> rels = new ArrayList<String>();
        ZipFile zf = new ZipFile(apk);
        try {
            java.util.Enumeration<? extends ZipEntry> en = zf.entries();
            while (en.hasMoreElements()) {
                ZipEntry e = en.nextElement();
                String n = e.getName();
                if (!e.isDirectory() && n.startsWith("assets/mathlib/")) {
                    String rel = n.substring("assets/mathlib/".length());
                    File f = new File(mathlib(), rel);
                    if (!f.exists()) rels.add(rel);
                }
            }
        } finally { zf.close(); }
        final int total = rels.size();
        Log.i("LeanRunner", "mathlib copy start remaining=" + total);
        final java.util.concurrent.atomic.AtomicInteger doneCount = new java.util.concurrent.atomic.AtomicInteger(0);
        final java.util.concurrent.atomic.AtomicBoolean failed = new java.util.concurrent.atomic.AtomicBoolean(false);
        int threads = 4;
        Thread[] ts = new Thread[threads];
        for (int ti = 0; ti < threads; ti++) {
            final int idx = ti;
            ts[ti] = new Thread(new Runnable() {
                @Override public void run() {
                    try {
                        ZipFile z = new ZipFile(apk);
                        try {
                            for (int i = idx; i < rels.size(); i += 4) {
                                String rel = rels.get(i);
                                ZipEntry e = z.getEntry("assets/mathlib/" + rel);
                                if (e == null) continue;
                                File f = new File(mathlib(), rel);
                                f.getParentFile().mkdirs();
                                File tmp = new File(f.getParentFile(), f.getName() + ".tmp");
                                InputStream in = z.getInputStream(e);
                                OutputStream os = new java.io.BufferedOutputStream(new FileOutputStream(tmp), 131072);
                                byte[] buf = new byte[131072];
                                int n;
                                while ((n = in.read(buf)) > 0) os.write(buf, 0, n);
                                os.close();
                                in.close();
                                tmp.renameTo(f);
                                int c = doneCount.incrementAndGet();
                                if (c % 1000 == 0) Log.i("LeanRunner", "mathlib copied " + c + "/" + total);
                            }
                        } finally { z.close(); }
                    } catch (Throwable t) {
                        failed.set(true);
                        Log.i("LeanRunner", "mathlib copy error " + t);
                    }
                }
            }, "mathlib-copy-" + ti);
            ts[ti].start();
        }
        for (Thread t : ts) t.join();
        try { stopService(new Intent(MainActivity.this, PrepService.class)); } catch (Throwable tt) {}
        if (failed.get()) throw new Exception("mathlib copy failed");
        try { done.createNewFile(); } catch (Throwable tt) {}
        long sec = (System.currentTimeMillis() - t0) / 1000;
        setStatus("mathlib 就绪 " + sec + "s", GREEN);
        Log.i("LeanRunner", "mathlib ready files=" + total + " sec=" + sec);
    }

    private String leanPath() {
        List<String> paths = new ArrayList<String>();
        File base = mathlib();
        paths.add(new File(base, "olean").getAbsolutePath());
        File[] ds = new File(base, "deps").listFiles();
        if (ds != null) for (File d : ds) paths.add(d.getAbsolutePath());
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < paths.size(); i++) {
            if (i > 0) sb.append(":");
            sb.append(paths.get(i));
        }
        return sb.toString();
    }

    private void doCompile() {
        long t0 = System.currentTimeMillis();
        try {
            if (!new File(toolchain(), "bin/lean").exists() || !new File(toolchain(), ".v5").exists()) {
                setStatus("释放工具链…", AMBER);
                setOutput("首次启动：正在释放 Lean 工具链…\n", "准备中");
                extractAssets("toolchain", toolchain());
                try { new File(toolchain(), ".v5").createNewFile(); } catch (Throwable tt) {}
            }
            if (!new File(dir, "mathlib/.complete").exists()) {
                prepareMathlib();
            }
            setStatus("编译中…", ACCENT);
            String code = codeSnapshot;
            File work = new File(dir, "work");
            work.mkdirs();
            File f = new File(work, "Test.lean");
            FileOutputStream fos = new FileOutputStream(f);
            fos.write(code.getBytes("UTF-8"));
            fos.close();

            List<String> cmd = new ArrayList<String>();
            cmd.add(new File(toolchain(), "bin/lean").getAbsolutePath());
            cmd.add(f.getAbsolutePath());
            ProcessBuilder pb = new ProcessBuilder(cmd);
            pb.directory(work);
            java.util.Map<String, String> env = pb.environment();
            env.put("LD_LIBRARY_PATH", new File(toolchain(), "lib/lean").getAbsolutePath());
            env.put("LEAN_PATH", leanPath());
            env.put("HOME", dir.getAbsolutePath());
            pb.redirectErrorStream(true);
            Process p = pb.start();
            proc = p;
            final StringBuilder sb = new StringBuilder();
            Thread reader = new Thread(new Runnable() {
                @Override public void run() {
                    try {
                        BufferedReader r = new BufferedReader(new InputStreamReader(p.getInputStream(), "UTF-8"));
                        String line;
                        while ((line = r.readLine()) != null) {
                            synchronized (sb) { sb.append(line).append("\n"); }
                        }
                    } catch (Exception e) { }
                }
            });
            reader.start();
            while (true) {
                try {
                    if (p.waitFor(300, java.util.concurrent.TimeUnit.MILLISECONDS)) break;
                    if (dirty) { p.destroy(); break; }
                } catch (InterruptedException ie) { break; }
            }
            proc = null;
            reader.join(2000);
            int exit = p.exitValue();
            double sec = (System.currentTimeMillis() - t0) / 1000.0;
            String text;
            synchronized (sb) { text = sb.toString(); }
            int errs = 0, warns = 0;
            for (String line : text.split("\n")) {
                if (line.contains("error")) errs++;
                else if (line.contains("warning")) warns++;
            }
            boolean ok = exit == 0 && errs == 0;
            String summary = ok ? String.format("✓ 通过 %.1fs", sec) : String.format("✗ %d 个错误 %.1fs", Math.max(errs, 1), sec);
            setStatus(summary, ok ? GREEN : RED);
            String header = "消息" + (errs > 0 ? " · " + errs + " 错误" : "") + (warns > 0 ? " · " + warns + " 警告" : "");
            String out = text.length() == 0 ? "（无输出）\n" : text;
            setOutput(out, header);
            Log.i("LeanRunner", "RESULT_BEGIN\n" + summary + "\n" + out + "\nRESULT_END");
        } catch (Exception e) {
            setStatus("✗ 运行出错", RED);
            setOutput("ERROR: " + e + "\n", "消息");
            Log.i("LeanRunner", "ERROR " + e);
        }
    }
}