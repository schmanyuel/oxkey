plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "dev.oxkey"
    compileSdk = 37

    defaultConfig {
        applicationId = "dev.oxkey.Oxkey"
        minSdk = 29
        targetSdk = 37
        versionCode = 2
        versionName = "0.2"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    buildFeatures { compose = true }

    sourceSets {
        // Fixtures of the Rust core double as test databases.
        getByName("androidTest").assets.directories.add("../../../core/tests/fixtures")
    }
}

dependencies {
    // UniFFI's Kotlin bindings load the core through JNA (Apache-2.0 option of its dual licence).
    implementation(variantOf(libs.jna) { artifactType("aar") })
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    implementation(libs.compose.icons)
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.viewmodel.compose)
    implementation(libs.lifecycle.process)
    implementation(libs.fragment)
    implementation(libs.biometric)
    implementation(libs.autofill)

    testImplementation("junit:junit:4.13.2")

    androidTestImplementation(platform(libs.compose.bom))
    androidTestImplementation(libs.compose.ui.test)
    androidTestImplementation(libs.test.runner)
    androidTestImplementation(libs.test.ext.junit)
    debugImplementation(libs.compose.ui.test.manifest)
}
