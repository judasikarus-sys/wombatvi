# SPDX-License-Identifier: AGPL-3.0-or-later
# Original WOMBATVI build file (2026-12-07).
# Repository tools: the asset-policy checker (docs/asset-policy.md).
# Builds standalone too (the pre-commit hook's own build, scripts/install-hooks.ps1).
if(CMAKE_SOURCE_DIR STREQUAL CMAKE_CURRENT_SOURCE_DIR)
    cmake_minimum_required(VERSION 3.20)
    project(wombatvi_tools LANGUAGES C)
    include(CTest)
    set(CMAKE_C_STANDARD 17)
    set(CMAKE_C_STANDARD_REQUIRED ON)
endif()

set(policy_flags -O2 -Wall -Wextra -Werror)
if(CMAKE_C_COMPILER_ID STREQUAL "MSVC")
    set(policy_flags /O2 /W4 /WX /utf-8 /D_CRT_SECURE_NO_WARNINGS)
endif()

add_library(wombatvi_policy_rules STATIC policy.c)
target_compile_options(wombatvi_policy_rules PRIVATE ${policy_flags})

add_executable(wombatvi_policy policy_main.c)
target_compile_options(wombatvi_policy PRIVATE ${policy_flags})
target_link_libraries(wombatvi_policy PRIVATE wombatvi_policy_rules)
if(MINGW)
    target_link_options(wombatvi_policy PRIVATE -static)
endif()

add_executable(wombatvi_policy_test policy_test.c)
target_compile_options(wombatvi_policy_test PRIVATE ${policy_flags})
target_link_libraries(wombatvi_policy_test PRIVATE wombatvi_policy_rules)

if(BUILD_TESTING)
    add_test(NAME wombatvi_policy_test COMMAND wombatvi_policy_test)
    # The whole repository; needs git (CI runs this in its Tests step instead).
    find_program(WOMBATVI_GIT git)
    if(WOMBATVI_GIT)
        get_filename_component(repo "${CMAKE_CURRENT_SOURCE_DIR}/../.." ABSOLUTE)
        add_test(NAME wombatvi_policy_repository COMMAND wombatvi_policy --root "${repo}")
    endif()
endif()
