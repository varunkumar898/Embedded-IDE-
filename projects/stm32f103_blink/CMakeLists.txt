cmake_minimum_required(VERSION 3.20)
project(stm32f103_blink LANGUAGES C CXX ASM)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 17)

add_executable(stm32f103_blink
    src/main.c
    src/startup_cortex_m.s
)

target_include_directories(stm32f103_blink PRIVATE
    src
)

target_link_options(stm32f103_blink PRIVATE
    -T ${CMAKE_CURRENT_SOURCE_DIR}/linker.ld
    -Wl,-Map=${CMAKE_CURRENT_BINARY_DIR}/stm32f103_blink.map
)

add_custom_command(TARGET stm32f103_blink POST_BUILD
    COMMAND arm-none-eabi-objcopy -O binary $<TARGET_FILE:stm32f103_blink> ${CMAKE_CURRENT_BINARY_DIR}/stm32f103_blink.bin
    COMMENT "Generating raw binary stm32f103_blink.bin"
)
