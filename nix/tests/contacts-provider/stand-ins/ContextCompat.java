package androidx.core.content;

import android.content.Context;

public final class ContextCompat {
  public static int checkSelfPermission(Context context, String permission) {
    return context.checkSelfPermission(permission);
  }
}
