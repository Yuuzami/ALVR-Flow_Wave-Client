package life.flow.alvr;

import android.Manifest;
import android.content.pm.PackageManager;
import android.os.Bundle;
import com.htc.vr.sdk.VRActivity;

// Java host for the Rust frontend. Extends VRActivity, loads the cdylib, then hands
// control to native via nativeInit -> WVR_RegisterMain(wave_main).
// Wave 5.2.0 only; 6.2.0's VRActivity needs Android 10.
public class WaveActivity extends VRActivity {
    private static final int MIC_PERMISSION_REQUEST_CODE = 1;

    static {
        System.loadLibrary("alvr_client_wave");
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        nativeInit();
        super.onCreate(savedInstanceState);
    }

    // Called from src/lib.rs right after WVR_Init succeeds (not from onCreate, since
    // nativeInit only registers wave_main - WVR_Init runs later on Wave's own thread).
    // WVROverlayService needs that VR context to actually draw the dialog in-headset.
    public void requestMicPermission() {
        runOnUiThread(() -> {
            if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED) {
                nativeOnPermissionsGranted();
            } else {
                requestPermissions(new String[] {
                    Manifest.permission.RECORD_AUDIO,
                }, MIC_PERMISSION_REQUEST_CODE);
            }
        });
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        // Mic is optional for streaming; let native proceed either way so it's never stuck
        // waiting. If denied, the user can still grant it later from Android settings.
        if (requestCode == MIC_PERMISSION_REQUEST_CODE) {
            nativeOnPermissionsGranted();
        }
    }

    // Implemented in src/lib.rs.
    private native void nativeInit();
    private native void nativeOnPermissionsGranted();
}
