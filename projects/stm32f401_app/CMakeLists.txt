cmake_minimum_required(VERSION 3.20)
project(stm32f401_app LANGUAGES C CXX ASM)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 17)

add_executable(stm32f401_app
    src/main.c
)

target_include_directories(stm32f401_app PRIVATE
    src
)
