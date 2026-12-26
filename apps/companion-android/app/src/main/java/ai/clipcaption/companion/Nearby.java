package ai.clipcaption.companion;

import org.json.JSONArray;
import org.json.JSONObject;
import javax.net.ssl.HttpsURLConnection;
import javax.net.ssl.SSLContext;
import javax.net.ssl.TrustManager;
import javax.net.ssl.X509TrustManager;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.cert.CertificateException;
import java.security.cert.X509Certificate;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;

final class Nearby {
    static final int JSON_LIMIT = 8 * 1024 * 1024;
    static final int PROXY_LIMIT = 128 * 1024 * 1024;
    static final int BUNDLE_LIMIT = 256 * 1024 * 1024;

    static final class Invitation {
        final String host, token, pin;
        final int port;

        Invitation(String input) throws Exception {
            if (input.length() > 512) throw new IOException("Invitation is too long.");
            URI uri = new URI(input.trim());
            if (!"clipcaptionai".equals(uri.getScheme()) || !"pair".equals(uri.getRawAuthority())
                    || !"".equals(uri.getRawPath()) || uri.getRawFragment() != null || uri.getRawQuery() == null) {
                throw new IOException("Scan a ClipCaptionAI pairing QR.");
            }
            Map<String, String> fields = new HashMap<>();
            for (String item : uri.getRawQuery().split("&", -1)) {
                int equals = item.indexOf('=');
                if (equals < 1 || fields.put(item.substring(0, equals), item.substring(equals + 1)) != null) {
                    throw new IOException("Invalid invitation fields.");
                }
            }
            token = fields.get("token");
            pin = fields.get("cert");
            if (fields.size() != 4 || !"1".equals(fields.get("v")) || !digest(token) || !digest(pin)) {
                throw new IOException("Unsupported invitation.");
            }
            String endpoint = fields.get("host");
            if (endpoint == null || !endpoint.matches("[0-9]{1,3}(\\.[0-9]{1,3}){3}:[1-9][0-9]{0,4}")) {
                throw new IOException("Enter a private desktop IPv4 address.");
            }
            String[] pair = endpoint.split(":");
            host = pair[0];
            port = Integer.parseInt(pair[1]);
            String[] parts = host.split("\\.");
            int[] octets = new int[4];
            for (int i = 0; i < octets.length; i++) {
                octets[i] = Integer.parseInt(parts[i]);
                if (octets[i] > 255 || !Integer.toString(octets[i]).equals(parts[i])) {
                    throw new IOException("Invalid desktop address.");
                }
            }
            if (port > 65535 || !(octets[0] == 10 || octets[0] == 127
                    || (octets[0] == 172 && octets[1] >= 16 && octets[1] <= 31)
                    || (octets[0] == 192 && octets[1] == 168))) {
                throw new IOException("The desktop must use a private IPv4 address.");
            }
        }
    }

    private final Invitation invitation;
    private final SSLContext tls;
    private volatile HttpsURLConnection active;
    private volatile boolean stopped;

    Nearby(Invitation invitation) throws Exception {
        this.invitation = invitation;
        tls = SSLContext.getInstance("TLS");
        tls.init(null, new TrustManager[]{new X509TrustManager() {
            @Override public void checkClientTrusted(X509Certificate[] chain, String auth) throws CertificateException {
                throw new CertificateException("Client verification is unavailable.");
            }
            @Override public void checkServerTrusted(X509Certificate[] chain, String auth) throws CertificateException {
                try {
                    if (chain == null || chain.length == 0) throw new CertificateException("Missing peer certificate.");
                    chain[0].checkValidity();
                    byte[] actual = sha().digest(chain[0].getEncoded());
                    if (!MessageDigest.isEqual(hex(actual).getBytes(StandardCharsets.US_ASCII),
                            invitation.pin.getBytes(StandardCharsets.US_ASCII))) {
                        throw new CertificateException("Desktop certificate does not match the QR.");
                    }
                } catch (CertificateException error) {
                    throw error;
                } catch (Exception error) {
                    throw new CertificateException(error);
                }
            }
            @Override public X509Certificate[] getAcceptedIssuers() { return new X509Certificate[0]; }
        }}, null);
    }

    void cancel() {
        stopped = true;
        HttpsURLConnection connection = active;
        if (connection != null) connection.disconnect();
    }

    private HttpsURLConnection open(String path) throws IOException {
        if (stopped) throw new InterruptedIOException("Transfer cancelled.");
        HttpsURLConnection connection = (HttpsURLConnection) new URL("https", invitation.host, invitation.port, path)
                .openConnection(Proxy.NO_PROXY);
        connection.setSSLSocketFactory(tls.getSocketFactory());
        connection.setInstanceFollowRedirects(false);
        connection.setConnectTimeout(12000);
        connection.setReadTimeout(12000);
        connection.setUseCaches(false);
        connection.setRequestProperty("Authorization", "Bearer " + invitation.token);
        active = connection;
        if (stopped) { connection.disconnect(); throw new InterruptedIOException("Transfer cancelled."); }
        return connection;
    }

    private static void require(HttpsURLConnection connection, int code) throws IOException {
        if (connection.getResponseCode() != code) throw new IOException("The desktop rejected the request. Check its Companion session.");
    }

    JSONObject receive(File folder) throws Exception {
        ByteArrayOutputStream content = new ByteArrayOutputStream();
        fetch("/timeline", content, JSON_LIMIT, sha());
        JSONObject timeline = new JSONObject(content.toString(StandardCharsets.UTF_8.name()));
        validate(timeline);
        JSONArray previews = timeline.getJSONArray("proxies");
        for (int i = 0; i < previews.length(); i++) {
            JSONObject proxy = previews.getJSONObject(i);
            File destination = new File(folder, proxy.getString("file"));
            MessageDigest hash = sha();
            int size;
            try (FileOutputStream file = new FileOutputStream(destination)) {
                size = fetch("/proxy/" + (i + 1), file, proxy.getInt("bytes"), hash);
            }
            if (size != proxy.getInt("bytes") || !hex(hash.digest()).equals(proxy.getString("sha256"))) {
                throw new IOException("A preview failed its size or checksum check.");
            }
        }
        return timeline;
    }

    private int fetch(String path, OutputStream output, int limit, MessageDigest digest) throws IOException {
        HttpsURLConnection connection = open(path);
        try {
            require(connection, 200);
            if (connection.getContentLengthLong() > limit) throw new IOException("Companion file exceeds its limit.");
            try (InputStream input = connection.getInputStream()) {
                byte[] buffer = new byte[64 * 1024];
                int total = 0;
                for (int count; (count = input.read(buffer)) >= 0; ) {
                    if (stopped) throw new InterruptedIOException("Transfer cancelled.");
                    total += count;
                    if (total > limit) throw new IOException("Companion file exceeds its limit.");
                    digest.update(buffer, 0, count);
                    output.write(buffer, 0, count);
                }
                return total;
            }
        } finally {
            connection.disconnect();
            active = null;
        }
    }

    static byte[] encodeReturn(JSONObject timeline) throws Exception {
        validate(timeline);
        byte[] result = timeline.toString().getBytes(StandardCharsets.UTF_8);
        if (result.length > JSON_LIMIT) throw new IOException("Edited timeline exceeds its size limit.");
        return result;
    }

    void send(JSONObject timeline) throws Exception {
        byte[] json = encodeReturn(timeline);
        HttpsURLConnection connection = open("/return");
        try {
            connection.setRequestMethod("POST");
            connection.setDoOutput(true);
            connection.setRequestProperty("Content-Type", "application/json");
            connection.setFixedLengthStreamingMode(json.length);
            try (OutputStream output = connection.getOutputStream()) { output.write(json); }
            require(connection, 204);
        } finally {
            connection.disconnect();
            active = null;
        }
    }

    static int proxyFor(JSONObject timeline, JSONObject clip) throws Exception {
        JSONArray proxies = timeline.getJSONArray("proxies");
        for (int i = 0; i < proxies.length(); i++) {
            JSONObject proxy = proxies.getJSONObject(i);
            if (proxy.getLong("source_start_ms") <= clip.getLong("start_ms")
                    && proxy.getLong("source_end_ms") >= clip.getLong("end_ms")) return i;
        }
        return -1;
    }

    static void validate(JSONObject timeline) throws Exception {
        long duration = timeline.getLong("source_duration_ms");
        JSONArray clips = timeline.getJSONArray("clips");
        JSONArray proxies = timeline.getJSONArray("proxies");
        if (timeline.getInt("version") != 1 || duration <= 0 || duration > 604800000
                || !digest(timeline.optString("source_sha256")) || !digest(timeline.optString("base_revision"))
                || clips.length() == 0 || clips.length() > 200 || clips.length() != proxies.length()) {
            throw new IOException("Invalid timeline.");
        }
        long bytes = 0;
        for (int i = 0; i < proxies.length(); i++) {
            JSONObject proxy = proxies.getJSONObject(i);
            long size = proxy.getLong("bytes");
            if (!String.format(java.util.Locale.ROOT, "clip-%03d.mp4", i + 1).equals(proxy.getString("file"))
                    || size < 1 || size > PROXY_LIMIT || !digest(proxy.optString("sha256"))
                    || !range(proxy.getLong("source_start_ms"), proxy.getLong("source_end_ms"), duration)) {
                throw new IOException("Invalid preview entry.");
            }
            bytes += size;
        }
        if (bytes > BUNDLE_LIMIT) throw new IOException("Preview bundle exceeds 256 MiB.");
        long length = 0;
        for (int i = 0; i < clips.length(); i++) {
            JSONObject clip = clips.getJSONObject(i);
            long start = clip.getLong("start_ms"), end = clip.getLong("end_ms");
            if (!range(start, end, duration) || proxyFor(timeline, clip) < 0
                    || !validText(clip.getString("label"))
                    || !clip.getString("role").matches("A-roll|B-roll|Clip")) {
                throw new IOException("Keep each clip inside its available preview.");
            }
            length += end - start;
        }
        if (length > 120000) throw new IOException("The edited timeline must fit in two minutes.");
        JSONArray words = timeline.getJSONArray("words");
        HashSet<Long> ids = new HashSet<>();
        for (int i = 0; i < words.length(); i++) {
            JSONObject word = words.getJSONObject(i);
            long id = word.getLong("id");
            if (id < 0 || !ids.add(id) || !range(word.getLong("start_ms"), word.getLong("end_ms"), duration)
                    || !validText(word.getString("text"))) throw new IOException("Invalid caption word or time.");
        }
    }

    private static boolean range(long start, long end, long duration) { return start >= 0 && end > start && end <= duration; }
    static boolean validText(String text) {
        return !text.trim().isEmpty() && text.getBytes(StandardCharsets.UTF_8).length <= 256
                && text.codePoints().noneMatch(Character::isISOControl);
    }
    private static boolean digest(String text) { return text != null && text.matches("[0-9a-f]{64}"); }
    private static MessageDigest sha() throws Exception { return MessageDigest.getInstance("SHA-256"); }
    private static String hex(byte[] bytes) {
        StringBuilder value = new StringBuilder(bytes.length * 2);
        for (byte b : bytes) value.append(Character.forDigit((b & 255) >> 4,16)).append(Character.forDigit(b & 15,16));
        return value.toString();
    }
}
