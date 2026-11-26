cmake_minimum_required(VERSION 3.20)
project(test bing light LANGUAGES C CXX ASM)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 17)

add_executable(test bing light
    src/main.c
)

target_include_directories(test bing light PRIVATE
    src
)
