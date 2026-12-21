# Role: R8 rules — keep the JNI entry points (called from C by name).
-keep class dev.kiteos.runner.NativeBridge { *; }
-keepclasseswithmembernames class * { native <methods>; }
