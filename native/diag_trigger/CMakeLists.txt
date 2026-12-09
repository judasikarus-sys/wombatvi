# SPDX-License-Identifier: AGPL-3.0-or-later
# PHONE.P0: rendering diagnostics DLL (frame clock, capture windows, null
# substitution sink). Built only with -DWOMBATVI_DIAGNOSTICS=ON; loaded only
# by victory built with the `diagnostics` feature.
find_package(Threads REQUIRED)
add_library(wombatvi_diag SHARED diag_trigger.cpp)
set_target_properties(wombatvi_diag PROPERTIES PREFIX "" CXX_STANDARD 20 CXX_STANDARD_REQUIRED ON CXX_EXTENSIONS OFF CXX_VISIBILITY_PRESET hidden)
target_compile_definitions(wombatvi_diag PRIVATE WOMBATVI_DIAG_EXPORTS)
target_include_directories(wombatvi_diag PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_libraries(wombatvi_diag PRIVATE Threads::Threads)
add_executable(wombatvi_diag_check diag_trigger_check.cpp)
set_target_properties(wombatvi_diag_check PROPERTIES CXX_STANDARD 20 CXX_STANDARD_REQUIRED ON CXX_EXTENSIONS OFF)
target_link_libraries(wombatvi_diag_check PRIVATE wombatvi_diag Threads::Threads)
foreach(t wombatvi_diag wombatvi_diag_check)
    target_compile_options(${t} PRIVATE -O2 -fno-lto -UNDEBUG -Wall -Wextra -Werror)
    target_link_options(${t} PRIVATE -fno-lto)
endforeach()
add_test(NAME wombatvi_diag_check COMMAND wombatvi_diag_check)
