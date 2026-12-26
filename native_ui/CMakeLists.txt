# Build nativo C++ (RmlUi 6.2 + Vulkan 1.1 + GLES 3.0 + FreeType + LunaSVG + nlohmann/json)
# para Pulso Cívico.
#
# Propósito y lógica:
# - Compila los 5 shaders GLSL 450 en `shaders/` a SPIR-V con `glslc` del Android NDK y los
#   incrusta en `generated_spv.h` mediante `tools/compile_shaders_header.py`.
# - Compila la interfaz RmlUi 6.2 en C++ (backends OpenGL ES 3.0 y Vulkan 1.1), el gestor
#   de logs (`LogManager`) y el protector contra fallos (`CrashGuard`) como
#   `libpulso_native_ui.so` para `arm64-v8a` (64 bits) y `armeabi-v7a` (32 bits).
# - Enlaza contra `libpulso_civico_core.so` (Rust 1.101.0 + Lua 5.5.1 + glow + ash 0.38)
#   y las librerías del sistema Android (`vulkan`, `GLESv3`, `EGL`, `android`, `log`, `dl`).

cmake_minimum_required(VERSION 3.22)
project(pulso_native_ui LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

include(FetchContent)

# 0. Compilación de shaders GLSL 450 -> SPIR-V -> generated_spv.h
find_package(Python3 REQUIRED COMPONENTS Interpreter)

set(GLSLC_CANDIDATES)
if(DEFINED CMAKE_ANDROID_NDK)
    list(APPEND GLSLC_CANDIDATES
        "${CMAKE_ANDROID_NDK}/shader-tools/linux-x86_64/glslc"
        "${CMAKE_ANDROID_NDK}/shader-tools/darwin-x86_64/glslc"
        "${CMAKE_ANDROID_NDK}/shader-tools/windows-x86_64/glslc.exe"
    )
endif()
if(DEFINED ENV{ANDROID_NDK_HOME})
    list(APPEND GLSLC_CANDIDATES
        "$ENV{ANDROID_NDK_HOME}/shader-tools/linux-x86_64/glslc"
        "$ENV{ANDROID_NDK_HOME}/shader-tools/darwin-x86_64/glslc"
        "$ENV{ANDROID_NDK_HOME}/shader-tools/windows-x86_64/glslc.exe"
    )
endif()
if(DEFINED ENV{ANDROID_NDK_ROOT})
    list(APPEND GLSLC_CANDIDATES
        "$ENV{ANDROID_NDK_ROOT}/shader-tools/linux-x86_64/glslc"
        "$ENV{ANDROID_NDK_ROOT}/shader-tools/darwin-x86_64/glslc"
        "$ENV{ANDROID_NDK_ROOT}/shader-tools/windows-x86_64/glslc.exe"
    )
endif()

if(DEFINED ANDROID_NDK)
    list(APPEND GLSLC_CANDIDATES
        "${ANDROID_NDK}/shader-tools/linux-x86_64/glslc"
        "${ANDROID_NDK}/shader-tools/darwin-x86_64/glslc"
        "${ANDROID_NDK}/shader-tools/windows-x86_64/glslc.exe"
    )
endif()

set(GLSLC_EXECUTABLE "")
foreach(CANDIDATE IN LISTS GLSLC_CANDIDATES)
    if(EXISTS "${CANDIDATE}")
        set(GLSLC_EXECUTABLE "${CANDIDATE}")
        break()
    endif()
endforeach()

if(NOT GLSLC_EXECUTABLE)
    find_program(GLSLC_EXECUTABLE
        NAMES glslc
        HINTS ${GLSLC_CANDIDATES}
        NO_CMAKE_FIND_ROOT_PATH
    )
endif()
if(NOT GLSLC_EXECUTABLE)
    message(FATAL_ERROR "No se encontró glslc en el Android NDK ni en PATH (requerido para shaders Vulkan 1.1).")
endif()
message(STATUS "Usando glslc: ${GLSLC_EXECUTABLE}")

set(SHADER_OUT_DIR "${CMAKE_CURRENT_BINARY_DIR}/generated")
file(MAKE_DIRECTORY "${SHADER_OUT_DIR}")

set(SPV_FILES)
set(HEADER_ARGS)
function(add_pulso_shader SYM_NAME SRC_REL SPV_NAME)
    set(SRC_FILE "${CMAKE_CURRENT_SOURCE_DIR}/shaders/${SRC_REL}")
    set(SPV_FILE "${SHADER_OUT_DIR}/${SPV_NAME}")
    add_custom_command(
        OUTPUT "${SPV_FILE}"
        COMMAND "${GLSLC_EXECUTABLE}" --target-env=vulkan1.1 -O "${SRC_FILE}" -o "${SPV_FILE}"
        DEPENDS "${SRC_FILE}"
        COMMENT "Compilando shader Vulkan 1.1 ${SRC_REL} -> ${SPV_NAME}"
        VERBATIM
    )
    set(SPV_FILES ${SPV_FILES} "${SPV_FILE}" PARENT_SCOPE)
    set(HEADER_ARGS ${HEADER_ARGS} "${SYM_NAME}" "${SPV_FILE}" PARENT_SCOPE)
endfunction()

add_pulso_shader(kSpvMapGlbVert   map_glb.vert    map_glb.vert.spv)
add_pulso_shader(kSpvMapGlbFrag   map_glb.frag    map_glb.frag.spv)
add_pulso_shader(kSpvRmlUiVert    rml_ui.vert     rml_ui.vert.spv)
add_pulso_shader(kSpvRmlUiTexFrag rml_ui_tex.frag rml_ui_tex.frag.spv)
add_pulso_shader(kSpvRmlUiColFrag rml_ui_col.frag rml_ui_col.frag.spv)

set(GENERATED_SPV_HEADER "${SHADER_OUT_DIR}/generated_spv.h")
set(SHADER_HEADER_SCRIPT "${CMAKE_CURRENT_SOURCE_DIR}/../tools/compile_shaders_header.py")
add_custom_command(
    OUTPUT "${GENERATED_SPV_HEADER}"
    COMMAND "${Python3_EXECUTABLE}" "${SHADER_HEADER_SCRIPT}" "${GENERATED_SPV_HEADER}" ${HEADER_ARGS}
    DEPENDS ${SPV_FILES} "${SHADER_HEADER_SCRIPT}"
    COMMENT "Generando cabecera SPIR-V incrustada ${GENERATED_SPV_HEADER}"
    VERBATIM
)

# 1. FreeType (motor de fuentes por defecto para RmlUi)
set(FT_DISABLE_ZLIB ON CACHE BOOL "" FORCE)
set(FT_DISABLE_BZIP2 ON CACHE BOOL "" FORCE)
set(FT_DISABLE_PNG ON CACHE BOOL "" FORCE)
set(FT_DISABLE_HARFBUZZ ON CACHE BOOL "" FORCE)
set(FT_DISABLE_BROTLI ON CACHE BOOL "" FORCE)
set(SKIP_INSTALL_ALL ON CACHE BOOL "" FORCE)
FetchContent_Declare(
    freetype
    GIT_REPOSITORY https://github.com/freetype/freetype.git
    GIT_TAG        VER-2-13-3
    GIT_SHALLOW    TRUE
)
FetchContent_MakeAvailable(freetype)
if(NOT TARGET Freetype::Freetype)
    add_library(Freetype::Freetype ALIAS freetype)
endif()

# 2. LunaSVG v3.2.1 + plutovg (requerido por RmlUi 6.2: boundingBox() y dimensiones int)
set(LUNASVG_BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
FetchContent_Declare(
    lunasvg
    GIT_REPOSITORY https://github.com/sammycage/lunasvg.git
    GIT_TAG        v3.2.1
    GIT_SUBMODULES "plutovg"
)
FetchContent_MakeAvailable(lunasvg)
if(NOT TARGET lunasvg::lunasvg)
    add_library(lunasvg::lunasvg ALIAS lunasvg)
endif()

# 3. nlohmann/json (header-only MIT para leer snapshots JSON de Rust de forma segura)
set(JSON_BuildTests OFF CACHE BOOL "" FORCE)
FetchContent_Declare(
    nlohmann_json
    GIT_REPOSITORY https://github.com/nlohmann/json.git
    GIT_TAG        v3.11.3
    GIT_SHALLOW    TRUE
)
FetchContent_MakeAvailable(nlohmann_json)

# 4. RmlUi 6.2 (HTML/CSS nativo en GPU sin WebView, con toque nativo y scroll inercial)
set(RMLUI_BACKEND "auto" CACHE STRING "" FORCE)
set(RMLUI_FONT_ENGINE "freetype" CACHE STRING "" FORCE)
set(RMLUI_SVG_PLUGIN ON CACHE BOOL "" FORCE)
set(RMLUI_LUA_BINDINGS OFF CACHE BOOL "" FORCE)
set(RMLUI_SAMPLES OFF CACHE BOOL "" FORCE)
set(RMLUI_TESTS OFF CACHE BOOL "" FORCE)
set(RMLUI_INSTALL OFF CACHE BOOL "" FORCE)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
FetchContent_Declare(
    rmlui
    GIT_REPOSITORY https://github.com/mikke89/RmlUi.git
    GIT_TAG        6.2
    GIT_SHALLOW    TRUE
)
FetchContent_MakeAvailable(rmlui)

# 5. Núcleo Rust precompilado por cargo-ndk (`arm64-v8a` / `armeabi-v7a`)
set(RUST_SO_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../android/app/src/main/jniLibs/${ANDROID_ABI}")
set(RUST_SO_PATH "${RUST_SO_DIR}/libpulso_civico_core.so")
if(NOT EXISTS "${RUST_SO_PATH}")
    message(FATAL_ERROR "Falta ${RUST_SO_PATH}. Ejecuta cargo-ndk antes de compilar con Gradle.")
endif()

# 6. Biblioteca JNI + controlador RmlUi + Vulkan 1.1 + LogManager + CrashGuard
add_library(pulso_native_ui SHARED
    src/log_manager.cpp
    src/crash_guard.cpp
    src/vulkan_context.cpp
    src/rml_render_gles3.cpp
    src/rml_render_vk11.cpp
    src/rml_system_android.cpp
    src/rml_file_android.cpp
    src/app_controller.cpp
    src/app_fonts_storage.cpp
    src/app_screens_lobby.cpp
    src/app_screens_game.cpp
    src/jni_bridge.cpp
    "${GENERATED_SPV_HEADER}"
)

target_include_directories(pulso_native_ui PRIVATE
    ${CMAKE_CURRENT_SOURCE_DIR}/include
    "${SHADER_OUT_DIR}"
)

target_compile_options(pulso_native_ui PRIVATE
    -Wall -Wextra -Wno-unused-parameter -O2
)

target_link_directories(pulso_native_ui PRIVATE
    "${RUST_SO_DIR}"
)

set_target_properties(pulso_native_ui PROPERTIES
    LINK_DEPENDS "${RUST_SO_PATH}"
)

target_link_libraries(pulso_native_ui PRIVATE
    RmlUi::RmlUi
    lunasvg
    freetype
    nlohmann_json::nlohmann_json
    pulso_civico_core
    android
    log
    GLESv3
    EGL
    vulkan
    dl
)
