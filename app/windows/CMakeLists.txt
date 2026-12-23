# Project-level configuration.
cmake_minimum_required(VERSION 3.14)
project(magnup LANGUAGES CXX)

# The name of the executable created for the application. Change this to change
# the on-disk name of your application.
set(BINARY_NAME "magnup")

# Explicitly opt in to modern CMake behaviors to avoid warnings with recent
# versions of CMake.
cmake_policy(VERSION 3.14...3.25)

# Define build configuration option.
get_property(IS_MULTICONFIG GLOBAL PROPERTY GENERATOR_IS_MULTI_CONFIG)
if(IS_MULTICONFIG)
  set(CMAKE_CONFIGURATION_TYPES "Debug;Profile;Release"
    CACHE STRING "" FORCE)
else()
  if(NOT CMAKE_BUILD_TYPE AND NOT CMAKE_CONFIGURATION_TYPES)
    set(CMAKE_BUILD_TYPE "Debug" CACHE
      STRING "Flutter build mode" FORCE)
    set_property(CACHE CMAKE_BUILD_TYPE PROPERTY STRINGS
      "Debug" "Profile" "Release")
  endif()
endif()
# Define settings for the Profile build mode.
set(CMAKE_EXE_LINKER_FLAGS_PROFILE "${CMAKE_EXE_LINKER_FLAGS_RELEASE}")
set(CMAKE_SHARED_LINKER_FLAGS_PROFILE "${CMAKE_SHARED_LINKER_FLAGS_RELEASE}")
set(CMAKE_C_FLAGS_PROFILE "${CMAKE_C_FLAGS_RELEASE}")
set(CMAKE_CXX_FLAGS_PROFILE "${CMAKE_CXX_FLAGS_RELEASE}")

# Use Unicode for all projects.
add_definitions(-DUNICODE -D_UNICODE)

# Compilation settings that should be applied to most targets.
#
# Be cautious about adding new options here, as plugins use this function by
# default. In most cases, you should add new options to specific targets instead
# of modifying this function.
function(APPLY_STANDARD_SETTINGS TARGET)
  target_compile_features(${TARGET} PUBLIC cxx_std_17)
  target_compile_options(${TARGET} PRIVATE /W4 /WX /wd4100)
  target_compile_options(${TARGET} PRIVATE /EHsc)
  target_compile_definitions(${TARGET} PRIVATE "_HAS_EXCEPTIONS=0")
  target_compile_definitions(${TARGET} PRIVATE "$<$<CONFIG:Debug>:_DEBUG>")
endfunction()

# Flutter library and tool build rules.
set(FLUTTER_MANAGED_DIR "${CMAKE_CURRENT_SOURCE_DIR}/flutter")
add_subdirectory(${FLUTTER_MANAGED_DIR})

# Application build; see runner/CMakeLists.txt.
add_subdirectory("runner")


# Plugins for Android-only features are not built into the Windows app:
# - firebase_core (Android push, karar 0040) would download and link the Firebase C++
#   SDK, which the Windows app never starts. Its directory is skipped and a stub with
#   the same target name and registration function (stubs/) is built instead.
# - jni (an Android helper) would link against a JDK if the build machine has one;
#   without JNI it builds nothing.
set(CMAKE_DISABLE_FIND_PACKAGE_JNI TRUE)
set(MAGNUP_SKIPPED_PLUGINS firebase_core)
function(add_subdirectory source_dir)
  foreach(skipped ${MAGNUP_SKIPPED_PLUGINS})
    if("${source_dir}" MATCHES "/${skipped}/windows$")
      return()
    endif()
  endforeach()
  # Plugins report their extra DLLs (libmpv-2.dll, libwebrtc.dll...) with
  # set(<plugin>_bundled_libraries ... PARENT_SCOPE); inside this wrapper that lands in
  # the function's scope, so pass it on to the caller.
  set(plugin_name "")
  if("${source_dir}" MATCHES "/([^/]+)/windows$")
    set(plugin_name "${CMAKE_MATCH_1}")
  endif()
  _add_subdirectory(${ARGV})
  if(plugin_name)
    set(${plugin_name}_bundled_libraries "${${plugin_name}_bundled_libraries}" PARENT_SCOPE)
  endif()
endfunction()
add_library(firebase_core_plugin SHARED "stubs/firebase_core_stub.cpp")
target_include_directories(firebase_core_plugin PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/stubs/include")
target_link_libraries(firebase_core_plugin PRIVATE flutter)
target_compile_features(firebase_core_plugin PRIVATE cxx_std_17)

# Generated plugin build rules, which manage building the plugins and adding
# them to the application.
include(flutter/generated_plugins.cmake)

# webview_all_windows still builds with the old /await coroutines; MSVC 14.5x turns
# their deprecation into an error (STL1011) unless this is defined.
if(TARGET webview_all_windows_plugin)
  target_compile_definitions(webview_all_windows_plugin PRIVATE
    _SILENCE_EXPERIMENTAL_COROUTINE_DEPRECATION_WARNINGS)
endif()


# === Installation ===
# Support files are copied into place next to the executable, so that it can
# run in place. This is done instead of making a separate bundle (as on Linux)
# so that building and running from within Visual Studio will work.
set(BUILD_BUNDLE_DIR "$<TARGET_FILE_DIR:${BINARY_NAME}>")
# Make the "install" step default, as it's required to run.
set(CMAKE_VS_INCLUDE_INSTALL_TO_DEFAULT_BUILD 1)
if(CMAKE_INSTALL_PREFIX_INITIALIZED_TO_DEFAULT)
  set(CMAKE_INSTALL_PREFIX "${BUILD_BUNDLE_DIR}" CACHE PATH "..." FORCE)
endif()

set(INSTALL_BUNDLE_DATA_DIR "${CMAKE_INSTALL_PREFIX}/data")
set(INSTALL_BUNDLE_LIB_DIR "${CMAKE_INSTALL_PREFIX}")

install(TARGETS ${BINARY_NAME} RUNTIME DESTINATION "${CMAKE_INSTALL_PREFIX}"
  COMPONENT Runtime)

install(FILES "${FLUTTER_ICU_DATA_FILE}" DESTINATION "${INSTALL_BUNDLE_DATA_DIR}"
  COMPONENT Runtime)

install(FILES "${FLUTTER_LIBRARY}" DESTINATION "${INSTALL_BUNDLE_LIB_DIR}"
  COMPONENT Runtime)

if(PLUGIN_BUNDLED_LIBRARIES)
  install(FILES "${PLUGIN_BUNDLED_LIBRARIES}"
    DESTINATION "${INSTALL_BUNDLE_LIB_DIR}"
    COMPONENT Runtime)
endif()

# The Rust core (crates/magnup-ffi → magnup_ffi.dll), built with cargo before
# `flutter build windows` (.github/workflows/windows.yml), goes next to magnup.exe; the
# app loads it from there (lib/core/native.dart). MAGNUP_FFI_DLL (environment) may point
# at it; otherwise the workspace's target folder is used.
# Windows paths come with backslashes, which CMake would read as escapes.
file(TO_CMAKE_PATH "$ENV{MAGNUP_FFI_DLL}" MAGNUP_FFI_DLL)
if(NOT MAGNUP_FFI_DLL)
  foreach(candidate
      "${CMAKE_CURRENT_SOURCE_DIR}/../../target/x86_64-pc-windows-msvc/release/magnup_ffi.dll"
      "${CMAKE_CURRENT_SOURCE_DIR}/../../target/release/magnup_ffi.dll")
    if(NOT MAGNUP_FFI_DLL AND EXISTS "${candidate}")
      set(MAGNUP_FFI_DLL "${candidate}")
    endif()
  endforeach()
endif()
if(MAGNUP_FFI_DLL AND EXISTS "${MAGNUP_FFI_DLL}")
  install(FILES "${MAGNUP_FFI_DLL}" DESTINATION "${INSTALL_BUNDLE_LIB_DIR}"
    COMPONENT Runtime)
else()
  message(WARNING "magnup_ffi.dll not found: build it first (cargo build --release -p magnup-ffi); the app cannot start without it.")
endif()

# Copy the native assets provided by the hook/build.dart from all packages.
set(NATIVE_ASSETS_DIR "${PROJECT_BUILD_DIR}native_assets/windows/")
install(DIRECTORY "${NATIVE_ASSETS_DIR}"
   DESTINATION "${INSTALL_BUNDLE_LIB_DIR}"
   COMPONENT Runtime)

# Fully re-copy the assets directory on each build to avoid having stale files
# from a previous install.
set(FLUTTER_ASSET_DIR_NAME "flutter_assets")
install(CODE "
  file(REMOVE_RECURSE \"${INSTALL_BUNDLE_DATA_DIR}/${FLUTTER_ASSET_DIR_NAME}\")
  " COMPONENT Runtime)
install(DIRECTORY "${PROJECT_BUILD_DIR}/${FLUTTER_ASSET_DIR_NAME}"
  DESTINATION "${INSTALL_BUNDLE_DATA_DIR}" COMPONENT Runtime)

# Install the AOT library on non-Debug builds only.
install(FILES "${AOT_LIBRARY}" DESTINATION "${INSTALL_BUNDLE_DATA_DIR}"
  CONFIGURATIONS Profile;Release
  COMPONENT Runtime)
