# Release is minified (the toolchain turns on R8 and resource shrinking).
# BoltFFI's jni_glue.c binds Java_mitaoemate_core_Native_* and resolves callback bridges and
# BoltFfiErrorBufferException by exact class/method name via JNI FindClass / GetStaticMethodID.
-keep class mitaoemate.core.Native { *; }
-keep class mitaoemate.core.*Callbacks { *; }
-keep class mitaoemate.core.BoltFfiErrorBufferException { <init>(byte[]); }
