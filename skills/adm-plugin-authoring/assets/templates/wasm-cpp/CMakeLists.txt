cmake_minimum_required(VERSION 3.22)
project(adm_plugin_cpp LANGUAGES C CXX)

# Configure with wasi-sdk toolchain (wasm32-wasip2):
#   cmake -B build \
#     -DCMAKE_TOOLCHAIN_FILE=$WASI_SDK_PATH/share/cmake/wasi-sdk-p2.cmake \
#     -DADM_WIT_DIR=/path/to/adownloadmanager/wit/adm-plugin/v0.2
#   cmake --build build

set(CMAKE_C_STANDARD 11)
set(CMAKE_C_STANDARD_REQUIRED ON)
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

set(ADM_WIT_DIR "${CMAKE_CURRENT_SOURCE_DIR}/wit" CACHE PATH "Directory containing ADM WIT v0.2 world.wit")
set(WIT_BINDGEN_EXECUTABLE "wit-bindgen" CACHE FILEPATH "Path to wit-bindgen CLI")

set(BINDINGS_DIR "${CMAKE_CURRENT_BINARY_DIR}/bindings")
set(BINDINGS_H "${BINDINGS_DIR}/plugin.h")
set(BINDINGS_C "${BINDINGS_DIR}/plugin.c")
set(BINDINGS_OBJ "${BINDINGS_DIR}/plugin_component_type.o")

file(MAKE_DIRECTORY "${BINDINGS_DIR}")

add_custom_command(
  OUTPUT "${BINDINGS_H}" "${BINDINGS_C}" "${BINDINGS_OBJ}"
  COMMAND "${WIT_BINDGEN_EXECUTABLE}" c "${ADM_WIT_DIR}" --world plugin --out-dir "${BINDINGS_DIR}"
  DEPENDS "${ADM_WIT_DIR}/world.wit"
  COMMENT "Generating C WIT bindings for adm:plugin@0.2.0 (world plugin)"
  VERBATIM
)

add_executable(plugin.wasm
  plugin.cpp
  "${BINDINGS_C}"
  "${BINDINGS_OBJ}"
)

target_include_directories(plugin.wasm PRIVATE "${BINDINGS_DIR}")
target_compile_options(plugin.wasm PRIVATE
  -Os
  -Wall
  -Wextra
  $<$<COMPILE_LANGUAGE:CXX>:-fno-exceptions -fno-rtti>
)

# Emit a WASI Preview 2 WebAssembly Component reactor (no _start entrypoint).
target_link_options(plugin.wasm PRIVATE
  -mexec-model=reactor
  -Wl,--strip-all
)

set_target_properties(plugin.wasm PROPERTIES
  SUFFIX ""
  RUNTIME_OUTPUT_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
)
