# R8 rules of our own (release builds). What needs no rule here:
#  - Capacitor plugins and their @PluginMethod functions: @capacitor/android's own rules keep them
#  - JNI functions (SealworksOcrPlugin, ScanNative): proguard-android-optimize.txt keeps the names of native methods and
#    of their classes, which libsw_ocr_jni.so looks up as Java_com_falconoon_sealworks_...
#  - Compose, AndroidX: rules inside the libraries

# Line numbers in crash reports (read back with the build's mapping.txt)
-keepattributes SourceFile,LineNumberTable
-renamesourcefileattribute SourceFile
