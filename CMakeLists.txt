cmake_minimum_required(VERSION 3.20)
project(WOMBATVI LANGUAGES C CXX ASM)

if(NOT WIN32 OR NOT CMAKE_SIZEOF_VOID_P EQUAL 8
    OR NOT CMAKE_CXX_COMPILER_ID STREQUAL "GNU"
    OR NOT CMAKE_C_COMPILER_ID STREQUAL "GNU")
    message(FATAL_ERROR "Use the Windows x64 GNU UCRT toolchain for the native DLL.")
endif()

option(WOMBATVI_FORTRAN_RAM "Include the Fortran RAM-cache backend" OFF)
option(WOMBATVI_NUMERICAL_CHECK "Build the C++/Fortran numerical comparator" OFF)
option(WOMBATVI_DXR_PROBE "Build the standalone DXR validation scene" OFF)

if(WOMBATVI_FORTRAN_RAM OR WOMBATVI_NUMERICAL_CHECK)
    enable_language(Fortran)
    if(NOT CMAKE_Fortran_COMPILER_ID STREQUAL "GNU")
        message(FATAL_ERROR "The optional Fortran targets require GNU Fortran.")
    endif()
endif()

add_compile_options(
    "$<$<COMPILE_LANGUAGE:C>:-std=c17>"
    "$<$<COMPILE_LANGUAGE:CXX>:-std=c++20>")
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

set(native crates/experimental-memory/native)
set(resource_asm ${native}/resource_admin.asm)
set_source_files_properties(${resource_asm} PROPERTIES
    LANGUAGE ASM COMPILE_OPTIONS "-x;assembler-with-cpp")

add_library(fox_bc7_entropy SHARED
    ${native}/memory.c
    ${native}/bc7_entropy.cpp
    ${native}/bc7_blocks.cpp
    ${native}/bc7_workspace.cpp
    ${native}/preload.cpp
    ${native}/preload_cache.cpp
    native/ram_budget.cpp
    native/texture_admission.cpp
    ${resource_asm})
set_target_properties(fox_bc7_entropy PROPERTIES PREFIX "")
target_compile_options(fox_bc7_entropy PRIVATE
    "$<$<COMPILE_LANGUAGE:C,CXX>:-O2;-fno-lto;-Wall;-Wextra;-Werror>")
target_link_options(fox_bc7_entropy PRIVATE -fno-lto -static-libgcc -static-libstdc++)

if(WOMBATVI_FORTRAN_RAM)
    target_sources(fox_bc7_entropy PRIVATE ${native}/texture_ram.f90)
    target_compile_definitions(fox_bc7_entropy PRIVATE
        "$<$<COMPILE_LANGUAGE:CXX>:FOX_TEXTURE_FORTRAN>")
    target_compile_options(fox_bc7_entropy PRIVATE
        "$<$<COMPILE_LANGUAGE:Fortran>:-cpp;-std=f2018;-O2;-Wall;-Wextra;-Werror>")
    target_link_options(fox_bc7_entropy PRIVATE
        "-Wl,--exclude-symbols=fox_fram_create_v1:fox_fram_destroy_v1:fox_fram_request_v1:fox_fram_read_batch_v1:fox_fram_stats_v1")
endif()

include(CTest)
if(WOMBATVI_NUMERICAL_CHECK)
    add_executable(wombatvi_numerical_check
        ${native}/bc7_check.c
        ${native}/bc7_entropy.cpp
        ${native}/resources.cpp
        ${native}/cache_analytics.f90
        ${resource_asm})
    target_compile_options(wombatvi_numerical_check PRIVATE
        "$<$<COMPILE_LANGUAGE:C,CXX,Fortran>:-O3;-Wall;-Wextra;-Werror>"
        "$<$<COMPILE_LANGUAGE:Fortran>:-std=f2018>")
    add_test(NAME wombatvi_numerical_check COMMAND wombatvi_numerical_check)
endif()

if(WOMBATVI_DXR_PROBE)
    find_program(WOMBATVI_DXC NAMES dxc REQUIRED)
    set(scene_dxil "${CMAKE_CURRENT_BINARY_DIR}/dxr_scene_dxil.h")
    add_custom_command(OUTPUT "${scene_dxil}"
        COMMAND "${WOMBATVI_DXC}" -T lib_6_3 -Fh "${scene_dxil}" -Vn dxr_scene_dxil
            "${CMAKE_CURRENT_SOURCE_DIR}/native/dxr_scene.hlsl"
        DEPENDS native/dxr_scene.hlsl
        VERBATIM)
    add_executable(wombatvi_dxr_probe native/dxr_probe.cpp native/dxr_scene.cpp "${scene_dxil}")
    target_include_directories(wombatvi_dxr_probe PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
    target_compile_options(wombatvi_dxr_probe PRIVATE -O2 -Wall -Wextra -Werror)
    target_link_libraries(wombatvi_dxr_probe PRIVATE d3d12 dxgi)
    add_test(NAME wombatvi_dxr_probe COMMAND wombatvi_dxr_probe)
    set_tests_properties(wombatvi_dxr_probe PROPERTIES SKIP_RETURN_CODE 77)
endif()
