plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "app.coffeecan"
    compileSdk = 34

    defaultConfig {
        // The same identity as the iPhone and Mac apps' bundle id.
        // The name on Google Play, where app.coffeecan was taken. The code keeps the namespace app.coffeecan.
        applicationId = "com.getcoffeecan.app"
        minSdk = 26
        targetSdk = 34
        versionCode = 1
        versionName = "1.0"

        // Only the kinds of device scripts/build-android.sh builds the core for.
        // Without this the JNA library's other prebuilt kinds are packaged too,
        // each without the core, and the app would crash on such a device.
        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    buildTypes {
        // The trial and the purchase are in the build that goes to Google Play.
        // A debug build, like one made from source, is not limited.
        debug {
            buildConfigField("boolean", "STORE", "false")
        }
        release {
            isMinifyEnabled = false
            buildConfigField("boolean", "STORE", "true")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    // The Rust core and its Kotlin bindings (scripts/build-android.sh): generated, not committed.
    sourceSets {
        getByName("main") {
            jniLibs.srcDirs("../Generated/jniLibs")
            kotlin.srcDirs("../Generated/bindings")
        }
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.4")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.4")
    implementation("androidx.activity:activity-compose:1.9.1")
    // The lock: the device's own fingerprint, face or screen lock.
    implementation("androidx.biometric:biometric:1.1.0")
    implementation("androidx.fragment:fragment-ktx:1.8.2")
    implementation(platform("androidx.compose:compose-bom:2024.06.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-graphics")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")

    // Google sign-in: access to the files this app created, through Play services.
    implementation("com.google.android.gms:play-services-auth:21.2.0")

    // The one-time purchase that unlocks the app after the free trial.
    implementation("com.android.billingclient:billing-ktx:7.1.1")

    // The generated bindings reach the core through JNA.
    implementation("net.java.dev.jna:jna:5.17.0@aar")

    debugImplementation("androidx.compose.ui:ui-tooling")
}
