package dev.oxkey.autofill;

import android.app.Activity;
import android.content.Context;
import android.os.Bundle;
import android.text.InputType;
import android.view.ViewStructure;
import android.widget.EditText;
import android.widget.LinearLayout;

/**
 * Test APK only: a login form whose fields claim the web domain 10.0.2.2, as a browser would, so the
 * autofill service can be tried by hand. (Autofill is never offered inside the service's own package.)
 * Java, because the test APK has no Kotlin runtime of its own when started as an app.
 */
public class DebugLoginActivity extends Activity {
    private static final class WebField extends EditText {
        private final String domain;

        WebField(Context context, String domain) {
            super(context);
            this.domain = domain;
        }

        @Override
        public void onProvideAutofillStructure(ViewStructure structure, int flags) {
            super.onProvideAutofillStructure(structure, flags);
            structure.setWebDomain(domain);
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        String domain = getIntent().getStringExtra("domain");
        if (domain == null) domain = "10.0.2.2";
        WebField username = new WebField(this, domain);
        username.setHint("Email");
        username.setAutofillHints("username");
        username.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS);
        WebField password = new WebField(this, domain);
        password.setHint("Password");
        password.setAutofillHints("password");
        password.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(48, 200, 48, 48);
        layout.addView(username);
        layout.addView(password);
        setContentView(layout);
    }
}
