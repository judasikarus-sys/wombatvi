# SPDX-License-Identifier: AGPL-3.0-or-later
cmake_minimum_required(VERSION 3.20)
project(WOMBATVI LANGUAGES C CXX ASM Fortran)

if(NOT WIN32 OR NOT CMAKE_SIZEOF_VOID_P EQUAL 8
    OR NOT CMAKE_CXX_COMPILER_ID STREQUAL "GNU"
    OR NOT CMAKE_C_COMPILER_ID STREQUAL "GNU"
    OR NOT CMAKE_Fortran_COMPILER_ID STREQUAL "GNU")
    message(FATAL_ERROR "Use the Windows x64 GNU UCRT toolchain for the native DLL.")
endif()

option(WOMBATVI_FORTRAN_RAM "Include the Fortran RAM-cache backend" OFF)
option(WOMBATVI_NUMERICAL_CHECK "Build the C++/Fortran numerical comparator" OFF)
option(WOMBATVI_DXR_PROBE "Build the standalone DXR validation scene" OFF)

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

# WOMBAT.BOOL: the native TILL/FRAN switch parser (header only) and its test.
add_executable(wombatvi_switch_test native/common/wombat_switch_test.c)
target_include_directories(wombatvi_switch_test PRIVATE native/common)
target_compile_options(wombatvi_switch_test PRIVATE -O2 -Wall -Wextra -Werror)
add_test(NAME wombatvi_switch_test COMMAND wombatvi_switch_test)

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
    add_library(wombatvi_dxr_backend STATIC
        native/dxr_backend.cpp native/dxr_instances.cpp native/dxr_instances_amd64.S)
    target_include_directories(wombatvi_dxr_backend PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/native")
    target_compile_options(wombatvi_dxr_backend PRIVATE
        "$<$<COMPILE_LANGUAGE:CXX>:-O2;-fno-lto;-Wall;-Wextra;-Werror>"
        "$<$<COMPILE_LANGUAGE:ASM>:-O2;-fno-lto>")
    add_executable(wombatvi_dxr_instances_check native/dxr_instances_check.cpp)
    target_compile_options(wombatvi_dxr_instances_check PRIVATE -O2 -fno-lto -Wall -Wextra -Werror)
    target_link_options(wombatvi_dxr_instances_check PRIVATE -fno-lto)
    target_link_libraries(wombatvi_dxr_instances_check PRIVATE wombatvi_dxr_backend)
    add_test(NAME wombatvi_dxr_instances_check COMMAND wombatvi_dxr_instances_check)
    add_executable(wombatvi_dxr_geometry_check native/dxr_geometry_check.cpp)
    target_compile_options(wombatvi_dxr_geometry_check PRIVATE -O2 -fno-lto -Wall -Wextra -Werror)
    target_link_options(wombatvi_dxr_geometry_check PRIVATE -fno-lto)
    add_test(NAME wombatvi_dxr_geometry_check COMMAND wombatvi_dxr_geometry_check)
    add_executable(wombatvi_dxr_budget_check native/dxr_budget_check.cpp)
    target_compile_options(wombatvi_dxr_budget_check PRIVATE -O2 -fno-lto -Wall -Wextra -Werror)
    target_link_options(wombatvi_dxr_budget_check PRIVATE -fno-lto)
    add_test(NAME wombatvi_dxr_budget_check COMMAND wombatvi_dxr_budget_check)
    # Headless validation DLL, deliberately separate from the texture DLL.
    add_library(wombatvi_dxr_scene SHARED native/dxr_scene.cpp "${scene_dxil}")
    set_target_properties(wombatvi_dxr_scene PROPERTIES PREFIX "" INTERPROCEDURAL_OPTIMIZATION OFF)
    target_compile_definitions(wombatvi_dxr_scene PRIVATE WOMBATVI_DXR_SCENE_EXPORTS)
    target_include_directories(wombatvi_dxr_scene PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
    target_compile_options(wombatvi_dxr_scene PRIVATE -O2 -fno-lto -Wall -Wextra -Werror)
    target_link_options(wombatvi_dxr_scene PRIVATE -fno-lto -static-libgcc -static-libstdc++)
    target_link_libraries(wombatvi_dxr_scene PRIVATE wombatvi_dxr_backend d3d12 dxgi)
    add_executable(wombatvi_dxr_probe native/dxr_probe.cpp)
    target_include_directories(wombatvi_dxr_probe PRIVATE native/common)
    target_compile_options(wombatvi_dxr_probe PRIVATE -O2 -fno-lto -Wall -Wextra -Werror)
    target_link_options(wombatvi_dxr_probe PRIVATE -fno-lto -static-libgcc -static-libstdc++)
    target_link_libraries(wombatvi_dxr_probe PRIVATE wombatvi_dxr_scene d3d12 dxgi)
    add_test(NAME wombatvi_dxr_probe COMMAND wombatvi_dxr_probe)
    set_tests_properties(wombatvi_dxr_probe PROPERTIES SKIP_RETURN_CODE 77)
endif()

# K.5: optional numerical texture scheduler; existing execution remains authoritative.
option(WOMBATVI_TEXTURE_SCHEDULER "Build the experimental texture scheduler" OFF)
if(WOMBATVI_TEXTURE_SCHEDULER)
    if(NOT CMAKE_Fortran_COMPILER_ID STREQUAL "GNU")
        message(FATAL_ERROR "The texture scheduler requires GNU Fortran.")
    endif()
    target_sources(fox_bc7_entropy PRIVATE
        native/texture_scheduler.cpp
        native/texture_priority.f90
        native/texture_budget.f90
        native/texture_scheduler_amd64.S
        native/k67_shadow.cpp
        native/texture_prediction_bridge.cpp
        native/upload_sched/upload_sched.c
        ${native}/texture_predict.f90)
    target_include_directories(fox_bc7_entropy PRIVATE ${native} native native/upload_sched)
    # TEXTURE.NUKE P0.6: C17 upload-ahead batch choice (replaces Rust scheduler logic).
    set_source_files_properties(native/upload_sched/upload_sched.c PROPERTIES COMPILE_OPTIONS "-Wpedantic")
    add_executable(upload_sched_check native/upload_sched/upload_sched_check.c)
    target_include_directories(upload_sched_check PRIVATE native native/upload_sched)
    target_link_libraries(upload_sched_check PRIVATE fox_bc7_entropy)
    target_compile_options(upload_sched_check PRIVATE -O2 -fno-lto -UNDEBUG -Wall -Wextra -Wpedantic -Werror)
    target_link_options(upload_sched_check PRIVATE -fno-lto)
    add_test(NAME upload_sched_check COMMAND upload_sched_check)
    add_executable(wombatvi_k67_check native/k67_check.cpp)
    target_link_libraries(wombatvi_k67_check PRIVATE fox_bc7_entropy)
    target_compile_options(wombatvi_k67_check PRIVATE -O2 -fno-lto -UNDEBUG -Wall -Wextra -Werror)
    target_link_options(wombatvi_k67_check PRIVATE -fno-lto)
    add_test(NAME wombatvi_k67_check COMMAND wombatvi_k67_check)
    # Preserve existing MinGW auto-export behavior even if explicit exports are present.
    target_link_options(fox_bc7_entropy PRIVATE "-Wl,--export-all-symbols")
    target_compile_options(fox_bc7_entropy PRIVATE
        "$<$<COMPILE_LANGUAGE:Fortran>:-std=f2018;-O2;-fno-lto;-Wall;-Wextra;-Werror>")
    set_source_files_properties(native/texture_scheduler_amd64.S PROPERTIES
        LANGUAGE ASM COMPILE_OPTIONS "-O2;-fno-lto")
endif()

# DESC.NUKE: mandatory Windows x64 native dynamic descriptor allocator.
add_subdirectory(native/descriptor_integration)

# Asset-policy checker (formerly the Rust xtask).
add_subdirectory(native/tools)
add_subdirectory(native/hle)

# PHONE.P0: rendering diagnostics DLL, for victory builds with `diagnostics` only.
option(WOMBATVI_DIAGNOSTICS "Build the rendering diagnostics DLL (wombatvi_diag)" OFF)
if(WOMBATVI_DIAGNOSTICS)
    add_subdirectory(native/diag_trigger)
endif()
