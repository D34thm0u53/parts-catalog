plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "com.d34thm0u53.partscatalog"
    compileSdk {
        version = release(37) { minorApiLevel = 1 }
    }

    defaultConfig {
        applicationId = "com.d34thm0u53.partscatalog"
        minSdk = 31
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
        // Same defaults as the CLI and web UI. Override with -PstdbHost=... -PstdbDb=...
        val host = providers.gradleProperty("stdbHost").getOrElse("https://maincloud.spacetimedb.com")
        val db = providers.gradleProperty("stdbDb").getOrElse("parts-catalog")
        buildConfigField("String", "STDB_HOST", "\"$host\"")
        buildConfigField("String", "STDB_DB", "\"$db\"")
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.11.1")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20250517")
    implementation("io.github.kazox61.spacetimedb:spacetimedb-sdk:0.1.0-dev")
    implementation("io.ktor:ktor-client-okhttp:3.6.3")
    implementation("io.ktor:ktor-client-websockets:3.6.3")
}
