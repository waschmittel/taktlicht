cmake_minimum_required(VERSION 3.22.1)
project(taktlicht_jni C)

add_library(taktlicht_ffi SHARED IMPORTED)
set_target_properties(taktlicht_ffi PROPERTIES
    IMPORTED_LOCATION "${CMAKE_CURRENT_SOURCE_DIR}/../jniLibs/${ANDROID_ABI}/libtaktlicht_ffi.so"
    IMPORTED_SONAME "libtaktlicht_ffi.so"
)

add_library(taktlicht_jni SHARED taktlicht_jni.c)
target_include_directories(taktlicht_jni PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}/../../../../../crates/taktlicht-ffi/include"
)
target_link_options(taktlicht_jni PRIVATE "-Wl,-z,max-page-size=16384")
target_link_libraries(taktlicht_jni android taktlicht_ffi)
