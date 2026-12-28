import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// The library has the version of the app.
val lys = Regex("(?m)^version = \"(\\d+)\\.(\\d+)\\.(\\d+)\"").find(file("../Cargo.toml").readText())!!.groupValues

android {
    namespace = "fr.lys.browser"
    compileSdk = 36
    defaultConfig {
        applicationId = "fr.lys.browser"
        minSdk = 30
        targetSdk = 36
        versionName = lys.drop(1).joinToString(".")
        versionCode = lys.drop(1).map { it.toInt() }.reduce { all, part -> all * 1000 + part }
    }
    buildTypes {
        debug { applicationIdSuffix = ".debug" }
        release { isMinifyEnabled = false }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    // What is in it is for the shops of apps, in a form that only Google can read.
    dependenciesInfo { includeInApk = false }
    lint { abortOnError = true }
}
kotlin { compilerOptions { jvmTarget = JvmTarget.JVM_17 } }

dependencies { implementation("androidx.webkit:webkit:1.14.0") }
