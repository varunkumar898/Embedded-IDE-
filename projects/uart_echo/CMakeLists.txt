cmake_minimum_required(VERSION 3.20)
project(uart_echo C ASM)

set(CMAKE_SYSTEM_NAME Generic)
set(CMAKE_SYSTEM_PROCESSOR arm)

set(MCU_FLAGS "-mcpu=cortex-m3 -mthumb")
set(CMAKE_C_FLAGS "${MCU_FLAGS} -O2 -Wall -Wextra -ffunction-sections -fdata-sections")
set(CMAKE_ASM_FLAGS "${MCU_FLAGS}")
set(CMAKE_EXE_LINKER_FLAGS "${MCU_FLAGS} -T${CMAKE_CURRENT_SOURCE_DIR}/STM32F103C8TX_FLASH.ld -Wl,--gc-sections -nostartfiles")

add_executable(uart_echo.elf
    Core/Src/main.c
    Core/Src/startup_stm32f103xb.s
)

add_custom_command(TARGET uart_echo.elf POST_BUILD
    COMMAND arm-none-eabi-objcopy -O binary $<TARGET_FILE:uart_echo.elf> ${CMAKE_CURRENT_BINARY_DIR}/uart_echo.bin
    COMMENT "Generating uart_echo.bin"
)
