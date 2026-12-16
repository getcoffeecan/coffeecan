import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "app.coffeecan"
    compileSdk = 36

    defaultConfig {
        // The same identity as the iPhone and Mac apps' bundle id.
        // The name on Google Play, where app.coffeecan was taken. The code keeps the namespace app.coffeecan.
        applicationId = "com.getcoffeecan.app"
        minSdk = 26
        // Google Play takes nothing lower for a new app since 31 August 2026.
        targetSdk = 36
        versionCode = 14
        versionName = "1.0"

        // Only the kinds of device scripts/build-android.sh builds the core for.
        // Without this the JNA library's other prebuilt kinds are packaged too,
        // each without the core, and the app would crash on such a device.
        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    // The key a release for Google Play is signed with (the "upload key"; Play signs what users get with its own).
    // It is not in the repo: a file of four lines outside it says where the key is, and a build without that file
    // leaves the release unsigned.
    //   storeFile=...  storePassword=...  keyAlias=...  keyPassword=...
    val upload = Properties().apply {
        val file = File(System.getenv("COFFEECAN_UPLOAD_KEY") ?: "${System.getProperty("user.home")}/.config/coffee-can/android-upload.properties")
        if (file.exists()) file.inputStream().use { load(it) }
    }
    signingConfigs {
        if (upload.containsKey("storeFile")) create("upload") {
            storeFile = File(upload.getProperty("storeFile"))
            storePassword = upload.getProperty("storePassword")
            keyAlias = upload.getProperty("keyAlias")
            keyPassword = upload.getProperty("keyPassword")
        }
    }

    buildTypes {
        // The trial and the purchase are in the build that goes to Google Play: a release signed with the
        // publisher's upload key, which is not in the repository. Any build made from source (a debug build, or a
        // release without that key) is not limited and asks for no purchase.
        debug {
            buildConfigField("boolean", "STORE", "false")
        }
        release {
            // Shrunk and renamed by R8, which Google Play asks for. What must keep its names (the core's
            // bindings, which JNA finds by name) is listed in proguard-rules.pro.
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            buildConfigField("boolean", "STORE", if (upload.containsKey("storeFile")) "true" else "false")
            signingConfig = signingConfigs.findByName("upload")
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
    implementation("com.google.android.gms:play-services-auth:21.5.0")

    // The one-time purchase that unlocks the app after the free trial.
    implementation("com.android.billingclient:billing-ktx:8.0.0")

    // The generated bindings reach the core through JNA.
    implementation("net.java.dev.jna:jna:5.17.0@aar")

    debugImplementation("androidx.compose.ui:ui-tooling")
}
