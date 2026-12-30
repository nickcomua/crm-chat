package androidx.activity;

import android.app.Activity;
import androidx.activity.result.ActivityResultCallback;
import androidx.activity.result.ActivityResultLauncher;
import androidx.activity.result.contract.ActivityResultContract;

/** Stands in for AndroidX's: the test's app has every permission and is never asked. */
public class ComponentActivity extends Activity {
  public <I, O> ActivityResultLauncher<I> registerForActivityResult(
      ActivityResultContract<I, O> contract, ActivityResultCallback<O> callback) {
    return new ActivityResultLauncher<I>() {
      @Override
      public void launch(I input) {
        throw new IllegalStateException("nothing is asked in this test");
      }
    };
  }
}
