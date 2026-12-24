cmake_minimum_required(VERSION 3.22)
project(stm32f401_app C CXX ASM)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 17)

add_executable(${PROJECT_NAME}
    Core/Src/main.c
    Core/Src/startup_stm32f401xe.s
)

target_include_directories(${PROJECT_NAME} PRIVATE
    Core/Inc
)

target_link_options(${PROJECT_NAME} PRIVATE
    -T${CMAKE_CURRENT_SOURCE_DIR}/STM32_FLASH.ld
    -Wl,-Map=${PROJECT_NAME}.map,--cref
)
