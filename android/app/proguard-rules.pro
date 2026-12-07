# What R8 must leave as it is in a release build.

# JNA calls into the Rust core by the names of classes, fields and methods, and is itself called from native code.
-keep class com.sun.jna.** { *; }
-keep class * extends com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.Structure { *; }
# JNA has parts for desktop Java that Android lacks.
-dontwarn java.awt.**
-dontwarn com.sun.jna.**

# The core's generated bindings: structures, callbacks and libraries that JNA maps by name.
-keep class uniffi.** { *; }
-keep interface uniffi.** { *; }

-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod
