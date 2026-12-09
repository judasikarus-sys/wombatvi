# SPDX-License-Identifier: AGPL-3.0-or-later
# PHONE.P0: rendering diagnostics DLL (frame clock, capture windows, null
# substitution sink). Built only with -DWOMBATVI_DIAGNOSTICS=ON; loaded only
# by victory built with the `diagnostics` feature.
find_package(Threads REQUIRED)
add_library(wombatvi_diag SHARED diag_trigger.cpp texture_trace.cpp)
set_target_properties(wombatvi_diag PROPERTIES PREFIX "" CXX_STANDARD 23 CXX_STANDARD_REQUIRED ON CXX_EXTENSIONS OFF CXX_VISIBILITY_PRESET hidden)
target_compile_definitions(wombatvi_diag PRIVATE WOMBATVI_DIAG_EXPORTS)
target_include_directories(wombatvi_diag PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_libraries(wombatvi_diag PRIVATE Threads::Threads)
add_executable(wombatvi_diag_check diag_trigger_check.cpp)
set_target_properties(wombatvi_diag_check PROPERTIES CXX_STANDARD 20 CXX_STANDARD_REQUIRED ON CXX_EXTENSIONS OFF)
target_link_libraries(wombatvi_diag_check PRIVATE wombatvi_diag Threads::Threads)
# TEXTURE.NUKE P0.4: the texture trace recorder (in wombatvi_diag), its
# check, and the analyzer (it replaced the deleted Python script).
add_executable(wombatvi_texture_trace_check texture_trace_check.cpp)
add_executable(wombatvi_texture_trace_report texture_trace_report.cpp)
set_target_properties(wombatvi_texture_trace_check wombatvi_texture_trace_report PROPERTIES CXX_STANDARD 23 CXX_STANDARD_REQUIRED ON CXX_EXTENSIONS OFF)
target_link_libraries(wombatvi_texture_trace_check PRIVATE wombatvi_diag)
foreach(t wombatvi_diag wombatvi_diag_check wombatvi_texture_trace_check wombatvi_texture_trace_report)
    target_compile_options(${t} PRIVATE -O2 -fno-lto -UNDEBUG -Wall -Wextra -Werror)
    target_link_options(${t} PRIVATE -fno-lto)
endforeach()
add_test(NAME wombatvi_diag_check COMMAND wombatvi_diag_check)
set(trace_fixture "${CMAKE_CURRENT_BINARY_DIR}/texture-trace-fixture")
add_test(NAME wombatvi_texture_trace_check COMMAND wombatvi_texture_trace_check "${trace_fixture}")
set_tests_properties(wombatvi_texture_trace_check PROPERTIES FIXTURES_SETUP texture_trace)
add_test(NAME wombatvi_texture_trace_report_memory COMMAND wombatvi_texture_trace_report "${trace_fixture}" 0x1000)
set_tests_properties(wombatvi_texture_trace_report_memory PROPERTIES FIXTURES_REQUIRED texture_trace
    PASS_REGULAR_EXPRESSION "first incorrect stage: memory at upload differs from the decoder's output")
add_test(NAME wombatvi_texture_trace_report_detiled COMMAND wombatvi_texture_trace_report "${trace_fixture}" 0x5000)
set_tests_properties(wombatvi_texture_trace_report_detiled PROPERTIES FIXTURES_REQUIRED texture_trace
    PASS_REGULAR_EXPRESSION "first incorrect stage: detiled output holds blocks not in title memory")
add_test(NAME wombatvi_texture_trace_report_absent COMMAND wombatvi_texture_trace_report "${trace_fixture}" 0x2000)
set_tests_properties(wombatvi_texture_trace_report_absent PROPERTIES FIXTURES_REQUIRED texture_trace WILL_FAIL TRUE)