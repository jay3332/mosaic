plugins {
  id("com.android.application")
  id("org.jetbrains.kotlin.android")
  id("org.jetbrains.kotlin.plugin.compose")
}

android {
  namespace = "com.example.shop"
  compileSdk = 35
  defaultConfig {
    applicationId = "com.example.shop"
    minSdk = 24
    targetSdk = 35
  }
  buildFeatures { compose = true }
  buildTypes {
    release {
      isMinifyEnabled = true
      proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
      signingConfig = signingConfigs.getByName("debug")
    }
  }
  compileOptions {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
  }
  kotlinOptions { jvmTarget = "17" }
}

dependencies {
  implementation("androidx.webkit:webkit:1.12.1")
  implementation(platform("androidx.compose:compose-bom:2024.12.01"))
  implementation("androidx.compose.foundation:foundation")
  implementation("androidx.activity:activity-compose:1.9.3")
}

// As the guide has it.
val mosaic by tasks.registering(Exec::class) {
  workingDir = rootDir
  commandLine("mosaic", "build", "mosaic", "--target", "web", "--out", "app/src/main/assets/review")
}
tasks.named("preBuild") { dependsOn(mosaic) }
