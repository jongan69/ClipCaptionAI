package ai.clipcaption.companion;

import android.content.ContentResolver;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import com.google.zxing.BinaryBitmap;
import com.google.zxing.DecodeHintType;
import com.google.zxing.RGBLuminanceSource;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.Collections;

final class InvitationImage {
    private static final int MAX_FILE_BYTES = 12 * 1024 * 1024;
    private static final int MAX_DECODED_EDGE = 2048;

    private InvitationImage() {}

    static String read(ContentResolver resolver, Uri uri) throws Exception {
        byte[] content;
        try (InputStream stream = resolver.openInputStream(uri);
             ByteArrayOutputStream buffer = new ByteArrayOutputStream()) {
            if (stream == null) throw new IOException("Could not open the selected image.");
            byte[] chunk = new byte[16 * 1024];
            for (int count; (count = stream.read(chunk)) != -1; ) {
                if (count > MAX_FILE_BYTES - buffer.size()) {
                    throw new IOException("Choose a QR image smaller than 12 MiB.");
                }
                buffer.write(chunk, 0, count);
            }
            content = buffer.toByteArray();
        }
        BitmapFactory.Options options = new BitmapFactory.Options();
        options.inJustDecodeBounds = true;
        BitmapFactory.decodeByteArray(content, 0, content.length, options);
        int edge = Math.max(options.outWidth, options.outHeight);
        if (options.outWidth < 1 || options.outHeight < 1 || edge > 16384) {
            throw new IOException("Choose a readable QR image up to 16384 pixels per side.");
        }
        options.inJustDecodeBounds = false;
        options.inSampleSize = 1;
        while ((edge + options.inSampleSize - 1) / options.inSampleSize > MAX_DECODED_EDGE) {
            options.inSampleSize *= 2;
        }
        Bitmap bitmap = BitmapFactory.decodeByteArray(content, 0, content.length, options);
        if (bitmap == null) throw new IOException("Could not decode the selected image.");
        try {
            int width = bitmap.getWidth(), height = bitmap.getHeight();
            if (width > MAX_DECODED_EDGE || height > MAX_DECODED_EDGE) {
                throw new IOException("Decoded QR image is too large.");
            }
            int[] pixels = new int[width * height];
            bitmap.getPixels(pixels, 0, width, 0, 0, width, height);
            BinaryBitmap frame = new BinaryBitmap(new HybridBinarizer(new RGBLuminanceSource(width, height, pixels)));
            return new QRCodeReader().decode(frame, Collections.singletonMap(DecodeHintType.TRY_HARDER, Boolean.TRUE)).getText();
        } finally {
            bitmap.recycle();
        }
    }
}
