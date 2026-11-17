cmake_minimum_required(VERSION 3.20)
project(dddd LANGUAGES C CXX ASM)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 17)

add_executable(dddd
    src/main.c
)

target_include_directories(dddd PRIVATE
    src
)
