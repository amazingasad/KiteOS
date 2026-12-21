# Role: builds the JNI shim (libkitejni.so) that links the Rust engine (libkiteos_native.so from jniLibs).
cmake_minimum_required(VERSION 3.22.1)
project(kitejni C)

add_library(kiteos_native SHARED IMPORTED)
set_target_properties(kiteos_native PROPERTIES
    IMPORTED_SONAME libkiteos_native.so
    IMPORTED_LOCATION ${CMAKE_CURRENT_SOURCE_DIR}/../jniLibs/${ANDROID_ABI}/libkiteos_native.so)

add_library(kitejni SHARED kitejni.c)
target_link_libraries(kitejni kiteos_native jnigraphics log)
