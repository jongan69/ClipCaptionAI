package ai.clipcaption.companion;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.view.View;
import android.widget.*;
import com.google.zxing.integration.android.IntentIntegrator;
import com.google.zxing.integration.android.IntentResult;
import org.json.JSONArray;
import org.json.JSONObject;
import java.io.File;
import java.io.IOException;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.Locale;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public final class CompanionActivity extends Activity {
    private static final int OPEN_PAIRING_IMAGE = 1501;
    private static final int SAVE_RETURN = 1502;
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private final Handler handler = new Handler(Looper.getMainLooper());
    private LinearLayout pane;
    private TextView status;
    private EditText invitation;
    private VideoView player;
    private Nearby nearby;
    private Nearby.Invitation connectedPeer;
    private byte[] pendingReturn;
    private JSONObject timeline;
    private File folder;
    private boolean busy, sent, readingQr;
    private int selected, playbackEnd = -1;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        show();
    }

    @Override protected void onDestroy() {
        stopPlayback();
        if (nearby != null) nearby.cancel();
        File previous = folder;
        worker.execute(() -> clean(previous));
        worker.shutdown();
        super.onDestroy();
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private void show() {
        stopPlayback();
        ScrollView scroll = new ScrollView(this);
        pane = new LinearLayout(this);
        pane.setOrientation(LinearLayout.VERTICAL);
        pane.setPadding(dp(16), dp(16), dp(16), dp(16));
        scroll.addView(pane);
        setContentView(scroll);
        TextView heading = new TextView(this);
        heading.setText("ClipCaption Companion");
        heading.setTextSize(25);
        pane.addView(heading);
        status = new TextView(this);
        status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        status.setPadding(0, dp(8), 0, dp(8));
        pane.addView(status);
        if (timeline == null) showInvitation();
        else showTimeline();
        if (busy && nearby != null) addButton("Cancel transfer", () -> {
            if (nearby != null) nearby.cancel();
            status.setText("Stopping transfer…");
        });
    }

    private void showInvitation() {
        addButton("Scan pairing QR", () -> new IntentIntegrator(this)
                .setDesiredBarcodeFormats(IntentIntegrator.QR_CODE)
                .setPrompt("Scan the private desktop QR")
                .setBeepEnabled(false)
                .setBarcodeImageEnabled(false)
                .initiateScan()).setEnabled(!busy && !readingQr);
        addButton("Open QR image", this::pickQrImage).setEnabled(!busy && !readingQr);
        invitation = field("Pairing invitation", "", InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        invitation.setEnabled(!busy && !readingQr);
        addButton("Review invitation", () -> review(invitation.getText().toString())).setEnabled(!busy && !readingQr);
    }

    private void pickQrImage() {
        Intent picker = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        picker.addCategory(Intent.CATEGORY_OPENABLE);
        picker.setType("image/*");
        startActivityForResult(picker, OPEN_PAIRING_IMAGE);
    }

    private void decodeQrImage(Uri uri) {
        readingQr = true;
        show();
        status.setText("Reading pairing QR…");
        worker.execute(() -> {
            String found = null;
            try { found = InvitationImage.read(getContentResolver(), uri); }
            catch (Exception ignored) { /* No image data or token goes into logs. */ }
            final String result = found;
            runOnUiThread(() -> {
                if (isDestroyed()) return;
                readingQr = false;
                show();
                if (result == null) status.setText("Could not read a pairing QR. Choose a clear, uncropped image.");
                else review(result);
            });
        });
    }

    @Override protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        if (requestCode == OPEN_PAIRING_IMAGE) {
            if (resultCode == RESULT_OK && data != null && data.getData() != null && !busy) {
                decodeQrImage(data.getData());
            }
            return;
        }
        if (requestCode == SAVE_RETURN) {
            byte[] output = pendingReturn;
            pendingReturn = null;
            if (resultCode == RESULT_OK && data != null && data.getData() != null && output != null) {
                saveReturn(data.getData(), output);
            }
            return;
        }
        IntentResult result = IntentIntegrator.parseActivityResult(requestCode, resultCode, data);
        if (result == null) {
            super.onActivityResult(requestCode, resultCode, data);
        } else if (result.getContents() != null && !busy) {
            review(result.getContents());
        }
    }

    private void review(String text) {
        try {
            Nearby.Invitation peer = new Nearby.Invitation(text);
            invitation.setText("");
            new AlertDialog.Builder(this).setTitle("Connect to desktop?")
                    .setMessage("Check that " + peer.host + " is the desktop showing the QR.")
                    .setNegativeButton("Cancel", null)
                    .setPositiveButton("Receive timeline", (dialog, item) -> receive(peer)).show();
        } catch (Exception error) { status.setText(error.getMessage()); }
    }

    private void receive(Nearby.Invitation invitation) {
        try { nearby = new Nearby(invitation); }
        catch (Exception error) { status.setText("Could not start nearby transfer."); return; }
        Nearby receiver = nearby;
        File staging = new File(getCacheDir(), "companion-" + UUID.randomUUID());
        busy = true;
        show();
        status.setText("Receiving and verifying previews…");
        worker.execute(() -> {
            try {
                if (!staging.mkdir()) throw new java.io.IOException("Could not prepare preview storage.");
                JSONObject result = receiver.receive(staging);
                runOnUiThread(() -> {
                    if (isDestroyed()) { clean(staging); return; }
                    busy = false;
                    folder = staging;
                    connectedPeer = invitation;
                    timeline = result;
                    selected = 0;
                    show();
                    status.setText("Timeline received.");
                });
            } catch (Exception error) {
                clean(staging);
                runOnUiThread(() -> finishWith(error.getMessage()));
            }
        });
    }

    private void showTimeline() {
        try {
            JSONArray clips = timeline.getJSONArray("clips");
            JSONObject clip = clips.getJSONObject(selected);
            ArrayList<String> names = new ArrayList<>();
            for (int index = 0; index < clips.length(); index++) names.add(clips.getJSONObject(index).getString("label"));
            Spinner picker = spinner(names);
            picker.setSelection(selected);
            picker.setEnabled(!busy);
            picker.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener() {
                @Override public void onNothingSelected(AdapterView<?> parent) {}
                @Override public void onItemSelected(AdapterView<?> owner, View view, int index, long id) {
                    if (selected != index) { selected = index; show(); }
                }
            });

            JSONObject proxy = timeline.getJSONArray("proxies").getJSONObject(Nearby.proxyFor(timeline, clip));
            int offset = proxy.getInt("source_start_ms");
            player = new VideoView(this);
            player.setVideoURI(Uri.fromFile(new File(folder, proxy.getString("file"))));
            pane.addView(player, new LinearLayout.LayoutParams(-1, dp(200)));
            addButton("Play cut", () -> {
                try {
                    playbackEnd = clip.getInt("end_ms") - offset;
                    player.seekTo(clip.getInt("start_ms") - offset);
                    player.start();
                    handler.removeCallbacks(stopAtTrim);
                    handler.post(stopAtTrim);
                } catch (Exception error) { status.setText("Could not start the preview."); }
            }).setEnabled(!busy);

            addButton("Move earlier", () -> move(-1)).setEnabled(!busy && !sent && selected > 0);
            addButton("Move later", () -> move(1)).setEnabled(!busy && !sent && selected + 1 < clips.length());
            EditText start = field("In (source seconds)", seconds(clip.getLong("start_ms")), InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL);
            EditText end = field("Out (source seconds)", seconds(clip.getLong("end_ms")), InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL);
            start.setEnabled(!busy && !sent);
            end.setEnabled(!busy && !sent);
            addButton("Apply trim", () -> editTrim(clip, start, end)).setEnabled(!busy && !sent);
            captionsFor(clip);
            addButton("Return edited timeline", this::send).setEnabled(!busy && !sent);
            addButton("Save editable return file", this::chooseReturnFile).setEnabled(!busy);
            addButton("Close timeline", this::reset).setEnabled(!busy);
        } catch (Exception error) { status.setText("Cannot open this edit."); }
    }

    private void captionsFor(JSONObject clip) throws Exception {
        JSONArray words = timeline.getJSONArray("words");
        ArrayList<JSONObject> relevant = new ArrayList<>();
        ArrayList<String> labels = new ArrayList<>();
        for (int i = 0; i < words.length(); i++) {
            JSONObject word = words.getJSONObject(i);
            if (word.getLong("start_ms") < clip.getLong("end_ms") && word.getLong("end_ms") > clip.getLong("start_ms")) {
                relevant.add(word);
                labels.add(word.getString("text"));
            }
        }
        if (relevant.isEmpty()) return;
        Spinner picker = spinner(labels);
        EditText text = field("Caption correction", labels.get(0), InputType.TYPE_CLASS_TEXT);
        picker.setEnabled(!busy && !sent);
        text.setEnabled(!busy && !sent);
        picker.setOnItemSelectedListener(new AdapterView.OnItemSelectedListener() {
            @Override public void onNothingSelected(AdapterView<?> parent) {}
            @Override public void onItemSelected(AdapterView<?> owner, View item, int index, long id) {
                text.setText(relevant.get(index).optString("text"));
            }
        });
        addButton("Apply correction", () -> {
            String value = text.getText().toString().trim();
            if (!Nearby.validText(value)) { status.setText("Enter a caption word up to 256 UTF-8 bytes."); return; }
            try {
                relevant.get(picker.getSelectedItemPosition()).put("text", value);
                show();
                status.setText("Caption updated.");
            } catch (Exception error) { status.setText("Could not update the caption."); }
        }).setEnabled(!busy && !sent);
    }

    private final Runnable stopAtTrim = new Runnable() {
        @Override public void run() {
            if (player == null || playbackEnd < 0) return;
            if (player.getCurrentPosition() >= playbackEnd) {
                player.pause();
                playbackEnd = -1;
            } else handler.postDelayed(this, 40);
        }
    };

    private void editTrim(JSONObject clip, EditText start, EditText end) {
        long oldStart = clip.optLong("start_ms"), oldEnd = clip.optLong("end_ms");
        try {
            clip.put("start_ms", milliseconds(start.getText().toString()));
            clip.put("end_ms", milliseconds(end.getText().toString()));
            Nearby.validate(timeline);
            show();
            status.setText("Trim applied.");
        } catch (Exception error) {
            try { clip.put("start_ms", oldStart).put("end_ms", oldEnd); }
            catch (Exception ignored) { status.setText("Could not restore the previous trim."); return; }
            status.setText(error.getMessage());
        }
    }

    private void move(int step) {
        try {
            JSONArray clips = timeline.getJSONArray("clips");
            JSONObject current = clips.getJSONObject(selected);
            clips.put(selected, clips.getJSONObject(selected + step));
            clips.put(selected + step, current);
            selected += step;
            show();
        } catch (Exception error) { status.setText("Could not reorder clips."); }
    }

    private void chooseReturnFile() {
        try {
            pendingReturn = Nearby.encodeReturn(timeline);
            Intent picker = new Intent(Intent.ACTION_CREATE_DOCUMENT);
            picker.addCategory(Intent.CATEGORY_OPENABLE);
            picker.setType("application/json");
            picker.putExtra(Intent.EXTRA_TITLE, "timeline-edited.json");
            startActivityForResult(picker, SAVE_RETURN);
        } catch (Exception error) {
            pendingReturn = null;
            status.setText(error.getMessage());
        }
    }

    private void saveReturn(Uri destination, byte[] output) {
        nearby = null;
        busy = true;
        show();
        status.setText("Saving editable return…");
        worker.execute(() -> {
            try (OutputStream stream = getContentResolver().openOutputStream(destination, "wt")) {
                if (stream == null) throw new IOException("Could not open the chosen file.");
                stream.write(output);
                stream.flush();
            } catch (Exception error) {
                runOnUiThread(() -> finishWith(error.getMessage()));
                return;
            }
            runOnUiThread(() -> finishWith("Saved. Open this return file in the desktop Companion panel."));
        });
    }

    private void send() {
        if (connectedPeer == null) { status.setText("No nearby session. Save an editable return file."); return; }
        try { nearby = new Nearby(connectedPeer); }
        catch (Exception error) { status.setText("Could not open the nearby session."); return; }
        Nearby receiver = nearby;
        JSONObject current = timeline;
        busy = true;
        show();
        status.setText("Returning edits…");
        worker.execute(() -> {
            try {
                receiver.send(current);
                runOnUiThread(() -> { sent = true; finishWith("The desktop accepted the edited timeline."); });
            } catch (Exception error) {
                runOnUiThread(() -> finishWith(error.getMessage()));
            }
        });
    }

    private void finishWith(String message) {
        if (isDestroyed()) return;
        busy = false;
        show();
        status.setText(message == null ? "The Companion transfer failed." : message);
    }

    private void reset() {
        stopPlayback();
        if (nearby != null) nearby.cancel();
        File previous = folder;
        worker.execute(() -> clean(previous));
        nearby = null;
        folder = null;
        timeline = null;
        sent = false;
        connectedPeer = null;
        pendingReturn = null;
        show();
    }

    private void stopPlayback() {
        handler.removeCallbacks(stopAtTrim);
        playbackEnd = -1;
        if (player != null) player.stopPlayback();
        player = null;
    }

    private static void clean(File path) {
        if (path == null) return;
        File[] files = path.listFiles();
        if (files != null) for (File file : files) file.delete();
        path.delete();
    }

    private Spinner spinner(ArrayList<String> items) {
        Spinner spinner = new Spinner(this);
        ArrayAdapter<String> adapter = new ArrayAdapter<>(this, android.R.layout.simple_spinner_item, items);
        adapter.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
        spinner.setAdapter(adapter);
        pane.addView(spinner);
        return spinner;
    }

    private EditText field(String hint, String value, int type) {
        EditText edit = new EditText(this);
        edit.setHint(hint);
        edit.setText(value);
        edit.setInputType(type);
        pane.addView(edit);
        return edit;
    }

    private Button addButton(String label, Runnable action) {
        Button button = new Button(this);
        button.setText(label);
        button.setOnClickListener(view -> action.run());
        pane.addView(button);
        return button;
    }

    private static String seconds(long millis) { return String.format(Locale.ROOT, "%.3f", millis / 1000.0); }
    private static long milliseconds(String seconds) throws Exception {
        double value = Double.parseDouble(seconds.replace(',', '.'));
        if (!Double.isFinite(value) || value < 0 || value > 604800) throw new java.io.IOException("Enter valid seconds.");
        return Math.round(value * 1000);
    }
}
