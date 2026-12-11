# SPDX-License-Identifier: AGPL-3.0-or-later
cmake_minimum_required(VERSION 3.20)
project(WOMBATVI_DESC5A LANGUAGES C CXX ASM Fortran)
if(NOT CMAKE_SIZEOF_VOID_P EQUAL 8 OR NOT CMAKE_CXX_COMPILER_ID STREQUAL "GNU"
    OR NOT CMAKE_Fortran_COMPILER_ID STREQUAL "GNU")
    message(FATAL_ERROR "GNU x64 required")
endif()
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_INTERPROCEDURAL_OPTIMIZATION OFF)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)
set(DESC1_SOURCE "${CMAKE_CURRENT_SOURCE_DIR}/../descriptor_allocator" CACHE PATH "Validated DESC1 source")
find_package(Threads REQUIRED)
option(WOMBATVI_FORTRAN_LAYOUT "Build the required Fortran texture layout engine" ON)
if(NOT WOMBATVI_FORTRAN_LAYOUT)
    message(FATAL_ERROR "The native texture layout engine is required. Set WOMBATVI_FORTRAN_LAYOUT=ON.")
endif()
# RT.A1/A2: the texture ownership registry ships in the same mandatory DLL.
add_library(wombatvi_descriptor_live SHARED allocator_live.cpp
    ../descriptor_virtual/descriptor_virtual.cpp "${DESC1_SOURCE}/descriptor_allocator_amd64.S"
    ../texture_registry/texture_registry.cpp ../texture_layout/texture_layout.f90 ../texture_layout/texture_format.f90 ../texture_layout/bcpack_bits.f90
    ../shader/sampling.cpp
    ../texture_alias/texture_alias.cpp
    ../lds_footprint/lds_footprint.cpp
    ../staging_pool/staging_ranges.c ../staging_pool/staging_pool.c ../staging_pool/staging_generation.c ../staging_pool/upload_queue.c ../staging_pool/staging_owner.c ../retire_queue/retire_queue.c ../retire_queue/pin_set.c)
# The parent adds an explicit C++20 flag. Override it for shader code only.
set_source_files_properties(../shader/sampling.cpp PROPERTIES COMPILE_OPTIONS "-std=c++23")
set_target_properties(wombatvi_descriptor_live PROPERTIES PREFIX "" CXX_VISIBILITY_PRESET hidden)
target_compile_definitions(wombatvi_descriptor_live PRIVATE WOMBATVI_DESC_EXPORTS)
target_compile_features(wombatvi_descriptor_live PRIVATE cxx_std_23)
target_include_directories(wombatvi_descriptor_live PUBLIC "${DESC1_SOURCE}" "${CMAKE_CURRENT_SOURCE_DIR}/../descriptor_virtual"
    "${CMAKE_CURRENT_SOURCE_DIR}/../texture_registry" "${CMAKE_CURRENT_SOURCE_DIR}/../texture_layout"
    "${CMAKE_CURRENT_SOURCE_DIR}/../texture_alias" "${CMAKE_CURRENT_SOURCE_DIR}/../lds_footprint"
    "${CMAKE_CURRENT_SOURCE_DIR}/../staging_pool"
    "${CMAKE_CURRENT_SOURCE_DIR}/../retire_queue")
target_link_libraries(wombatvi_descriptor_live PRIVATE Threads::Threads)
add_executable(desc5a_query_check query_check.cpp)
add_executable(desc5a_allocator_check "${DESC1_SOURCE}/descriptor_allocator_check.cpp")
add_executable(desc5bcd_virtual_check ../descriptor_virtual/descriptor_virtual_check.cpp)
add_executable(desc5bcd_concurrent_check ../descriptor_virtual/descriptor_concurrent_check.cpp)
add_executable(rta_texture_registry_check ../texture_registry/texture_registry_check.cpp)
add_executable(rta_texture_layout_check ../texture_layout/texture_layout_check.cpp)
# TEXTURE.NUKE P0.1: independent expected values for the native format table.
add_executable(rta_texture_format_check ../texture_layout/texture_format_check.cpp)
# SHADER.WAVE64.NATIVE: the LDS footprint prover, in the same DLL.
add_executable(wave64_lds_footprint_check ../lds_footprint/lds_footprint_check.cpp)
# TEXTURE.NUKE P0.5: the C17 staging-block free ranges (native staging owner).
add_executable(staging_ranges_check ../staging_pool/staging_ranges_check.c)
add_executable(staging_pool_check ../staging_pool/staging_pool_check.c)
add_executable(staging_generation_check ../staging_pool/staging_generation_check.c)
add_executable(retire_queue_check ../retire_queue/retire_queue_check.c)
add_executable(pin_set_check ../retire_queue/pin_set_check.c)
add_executable(upload_queue_check ../staging_pool/upload_queue_check.c)
add_executable(staging_owner_check ../staging_pool/staging_owner_check.c)
set_target_properties(wombatvi_descriptor_live staging_ranges_check staging_pool_check staging_generation_check retire_queue_check pin_set_check upload_queue_check staging_owner_check PROPERTIES C_STANDARD 17 C_STANDARD_REQUIRED ON C_EXTENSIONS OFF)
foreach(t desc5a_query_check desc5a_allocator_check desc5bcd_virtual_check desc5bcd_concurrent_check rta_texture_registry_check rta_texture_layout_check rta_texture_format_check wave64_lds_footprint_check staging_ranges_check staging_pool_check staging_generation_check retire_queue_check pin_set_check upload_queue_check staging_owner_check)
    target_link_libraries(${t} PRIVATE wombatvi_descriptor_live Threads::Threads)
endforeach()
foreach(t wombatvi_descriptor_live desc5a_query_check desc5a_allocator_check desc5bcd_virtual_check desc5bcd_concurrent_check rta_texture_registry_check rta_texture_layout_check rta_texture_format_check wave64_lds_footprint_check staging_ranges_check staging_pool_check staging_generation_check retire_queue_check pin_set_check upload_queue_check staging_owner_check)
    target_compile_options(${t} PRIVATE "$<$<COMPILE_LANGUAGE:CXX>:-O2;-fno-lto;-UNDEBUG;-Wall;-Wextra;-Werror>" "$<$<COMPILE_LANGUAGE:C>:-O2;-fno-lto;-UNDEBUG;-Wall;-Wextra;-Wpedantic;-Werror>" "$<$<COMPILE_LANGUAGE:ASM>:-O2;-fno-lto>"
        "$<$<COMPILE_LANGUAGE:Fortran>:-std=f2018;-O2;-fno-lto;-Wall;-Wextra;-Werror>")
    target_link_options(${t} PRIVATE -fno-lto)
endforeach()
# TEXTURE.NUKE P0.1: the BCPack record-to-block kernel is 10-30% faster at
# -O3 than at -O2 for BC3/4/5 (plain_stage_throughput; MIGRATION-STATUS).
set_source_files_properties(../texture_layout/bcpack_bits.f90 ../texture_layout/texture_layout.f90 PROPERTIES COMPILE_OPTIONS "-O3")
include(CTest)
add_test(NAME desc5a_query COMMAND desc5a_query_check)
add_test(NAME desc5a_allocator COMMAND desc5a_allocator_check "${CMAKE_CURRENT_BINARY_DIR}/desc5a-trace.txt")

add_test(NAME desc5bcd_virtual COMMAND desc5bcd_virtual_check)
add_test(NAME desc5bcd_concurrent COMMAND desc5bcd_concurrent_check)
add_test(NAME rta_texture_registry COMMAND rta_texture_registry_check)
add_test(NAME rta_texture_layout COMMAND rta_texture_layout_check)
add_test(NAME rta_texture_format COMMAND rta_texture_format_check)
add_test(NAME staging_ranges COMMAND staging_ranges_check)
add_test(NAME staging_pool COMMAND staging_pool_check)
add_test(NAME staging_generation COMMAND staging_generation_check)
add_test(NAME retire_queue COMMAND retire_queue_check)
add_test(NAME pin_set COMMAND pin_set_check)
add_test(NAME upload_queue COMMAND upload_queue_check)
add_test(NAME staging_owner COMMAND staging_owner_check)
# TEXTURE.NUKE P0.3: guest -> D3D12 footprints -> GPU upload, copy readback and HLSL Load (FXC cs_5_0;
# no device: SKIPPED, exit 77).
if(WIN32)
    add_executable(rta_upload_gpu_check ../texture_layout/upload_gpu_check.cpp)
    target_compile_definitions(rta_upload_gpu_check PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN)
    target_link_libraries(rta_upload_gpu_check PRIVATE wombatvi_descriptor_live d3d12 dxgi dxguid d3dcompiler)
    target_compile_options(rta_upload_gpu_check PRIVATE -O2 -fno-lto -UNDEBUG -Wall -Wextra -Werror)
    target_link_options(rta_upload_gpu_check PRIVATE -fno-lto)
    add_test(NAME rta_upload_gpu COMMAND rta_upload_gpu_check)
    set_tests_properties(rta_upload_gpu PROPERTIES TIMEOUT 120 SKIP_RETURN_CODE 77)
    # TEXTURE.NUKE P0.2: SW_64KB_S addresses against Microsoft's 64 KB standard swizzle on WARP
    # (independent implementation; no WARP or no support: SKIPPED, exit 77).
    add_executable(rta_standard_swizzle_warp_check ../texture_layout/standard_swizzle_warp_check.cpp)
    target_compile_definitions(rta_standard_swizzle_warp_check PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN)
    target_link_libraries(rta_standard_swizzle_warp_check PRIVATE wombatvi_descriptor_live d3d12 dxgi dxguid)
    target_compile_options(rta_standard_swizzle_warp_check PRIVATE -O2 -fno-lto -UNDEBUG -Wall -Wextra -Werror)
    target_link_options(rta_standard_swizzle_warp_check PRIVATE -fno-lto)
    add_test(NAME rta_standard_swizzle_warp COMMAND rta_standard_swizzle_warp_check)
    set_tests_properties(rta_standard_swizzle_warp PROPERTIES TIMEOUT 300 SKIP_RETURN_CODE 77)
endif()
add_test(NAME wave64_lds_footprint COMMAND wave64_lds_footprint_check)

# SHADOW.ALIAS.NATIVE: D3D12 fixture of the GPU write journal (synthetic HLSL;
# needs a SM 6.6 device: on Windows 10 the Agility runtime, copied from
# WOMBATVI_TEXREG_AGILITY_DIR into D3D12\ beside the fixture). Off by default.
option(WOMBATVI_TEXREG_GPU "Build the SHADOW.ALIAS.NATIVE D3D12 fixture" OFF)
if(WOMBATVI_TEXREG_GPU)
    set(WOMBATVI_DXC "" CACHE FILEPATH "DXC executable")
    set(WOMBATVI_TEXREG_AGILITY_VERSION 0 CACHE STRING "Agility SDK version the fixture exports; 0 uses the system runtime")
    set(WOMBATVI_TEXREG_AGILITY_DIR "" CACHE PATH "Folder holding that version's D3D12Core.dll")
    if(NOT WIN32 OR NOT EXISTS "${WOMBATVI_DXC}")
        message(FATAL_ERROR "The SHADOW.ALIAS GPU fixture requires Windows and DXC (WOMBATVI_DXC)")
    endif()
    set(journal_hlsl "${CMAKE_CURRENT_SOURCE_DIR}/../texture_registry/gpu_journal.hlsl")
    set(journal_write "${CMAKE_CURRENT_BINARY_DIR}/gpu_journal_write.dxil")
    set(journal_sample "${CMAKE_CURRENT_BINARY_DIR}/gpu_journal_sample.dxil")
    add_custom_command(OUTPUT "${journal_write}" COMMAND "${WOMBATVI_DXC}" -T cs_6_6 -E write_main -O2 -WX -Fo "${journal_write}" "${journal_hlsl}"
        DEPENDS "${journal_hlsl}" VERBATIM)
    add_custom_command(OUTPUT "${journal_sample}" COMMAND "${WOMBATVI_DXC}" -T cs_6_6 -E sample_main -O2 -WX -Fo "${journal_sample}" "${journal_hlsl}"
        DEPENDS "${journal_hlsl}" VERBATIM)
    add_custom_target(shadow_alias_shaders DEPENDS "${journal_write}" "${journal_sample}")
    add_executable(shadow_alias_gpu_check ../texture_registry/gpu_journal_gpu_check.cpp)
    add_dependencies(shadow_alias_gpu_check shadow_alias_shaders)
    target_compile_definitions(shadow_alias_gpu_check PRIVATE WOMBATVI_AGILITY_VERSION=${WOMBATVI_TEXREG_AGILITY_VERSION} NOMINMAX WIN32_LEAN_AND_MEAN)
    target_link_libraries(shadow_alias_gpu_check PRIVATE wombatvi_descriptor_live d3d12 dxgi dxguid Threads::Threads)
    target_compile_options(shadow_alias_gpu_check PRIVATE -O2 -fno-lto -UNDEBUG -Wall -Wextra -Werror)
    target_link_options(shadow_alias_gpu_check PRIVATE -fno-lto)
    if(NOT WOMBATVI_TEXREG_AGILITY_VERSION EQUAL 0)
        if(NOT EXISTS "${WOMBATVI_TEXREG_AGILITY_DIR}/D3D12Core.dll")
            message(FATAL_ERROR "WOMBATVI_TEXREG_AGILITY_VERSION is set: WOMBATVI_TEXREG_AGILITY_DIR must hold D3D12Core.dll")
        endif()
        file(COPY "${WOMBATVI_TEXREG_AGILITY_DIR}/D3D12Core.dll" DESTINATION "${CMAKE_CURRENT_BINARY_DIR}/D3D12")
    endif()
    add_test(NAME shadow_alias_gpu COMMAND shadow_alias_gpu_check "${journal_write}" "${journal_sample}")
    set_tests_properties(shadow_alias_gpu PROPERTIES TIMEOUT 120 WORKING_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}")

    # PHONE.SCREEN.NATIVE: a render target read only through heap indices
    # (direct SRV, placed copy, high slots, refresh, transitions), pixel-exact.
    set(phone_hlsl "${CMAKE_CURRENT_SOURCE_DIR}/phone_screen.hlsl")
    set(phone_dxil "")
    foreach(stage IN ITEMS vs ps cs)
        set(out "${CMAKE_CURRENT_BINARY_DIR}/phone_screen_${stage}.dxil")
        add_custom_command(OUTPUT "${out}" COMMAND "${WOMBATVI_DXC}" -T ${stage}_6_6 -E ${stage}_main -O2 -WX -Fo "${out}" "${phone_hlsl}"
            DEPENDS "${phone_hlsl}" VERBATIM)
        list(APPEND phone_dxil "${out}")
    endforeach()
    add_custom_target(phone_screen_shaders DEPENDS ${phone_dxil})
    add_executable(phone_screen_gpu_check phone_screen_gpu_check.cpp)
    add_dependencies(phone_screen_gpu_check phone_screen_shaders)
    target_compile_features(phone_screen_gpu_check PRIVATE cxx_std_20)
    target_compile_definitions(phone_screen_gpu_check PRIVATE WOMBATVI_AGILITY_VERSION=${WOMBATVI_TEXREG_AGILITY_VERSION} NOMINMAX WIN32_LEAN_AND_MEAN)
    target_link_libraries(phone_screen_gpu_check PRIVATE d3d12 dxgi dxguid)
    target_compile_options(phone_screen_gpu_check PRIVATE -O2 -fno-lto -UNDEBUG -Wall -Wextra -Werror)
    target_link_options(phone_screen_gpu_check PRIVATE -fno-lto)
    add_test(NAME phone_screen_gpu COMMAND phone_screen_gpu_check ${phone_dxil})
    set_tests_properties(phone_screen_gpu PROPERTIES TIMEOUT 120 SKIP_RETURN_CODE 77 WORKING_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}")
endif()
