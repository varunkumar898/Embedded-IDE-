cmake_minimum_required(VERSION 3.20)
project(stm32f030_blink LANGUAGES C ASM)

set(CMAKE_C_STANDARD 11)

add_executable(stm32f030_blink
    src/main.c
    src/startup_stm32f030x8.s
)

target_include_directories(stm32f030_blink PRIVATE
    src
)

target_link_options(stm32f030_blink PRIVATE
    -T ${CMAKE_CURRENT_SOURCE_DIR}/linker.ld
    -Wl,-Map=${CMAKE_CURRENT_BINARY_DIR}/stm32f030_blink.map
)

add_custom_command(TARGET stm32f030_blink POST_BUILD
    COMMAND arm-none-eabi-objcopy -O binary $<TARGET_FILE:stm32f030_blink> ${CMAKE_CURRENT_BINARY_DIR}/stm32f030_blink.bin
    COMMENT "Generating raw binary stm32f030_blink.bin"
)
