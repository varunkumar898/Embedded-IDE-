cmake_minimum_required(VERSION 3.20)
project(STM32F103C8T6 C ASM)

add_executable(${PROJECT_NAME} src/main.c)
target_link_options(${PROJECT_NAME} PRIVATE -T${CMAKE_CURRENT_SOURCE_DIR}/linker.ld)
