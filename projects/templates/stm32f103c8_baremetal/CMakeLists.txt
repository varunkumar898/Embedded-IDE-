cmake_minimum_required(VERSION 3.20)
project(stm32f103c8_baremetal LANGUAGES C ASM)

set(CMAKE_C_STANDARD 11)

set(MCU_FLAGS "-mcpu=cortex-m3 -mthumb -mfloat-abi=soft")
set(CMAKE_C_FLAGS "${CMAKE_C_FLAGS} ${MCU_FLAGS} -Wall -Wextra -O2 -ffunction-sections -fdata-sections")
set(CMAKE_ASM_FLAGS "${CMAKE_ASM_FLAGS} ${MCU_FLAGS} -x assembler-with-cpp")
set(CMAKE_EXE_LINKER_FLAGS "${CMAKE_EXE_LINKER_FLAGS} ${MCU_FLAGS} -T${CMAKE_CURRENT_SOURCE_DIR}/linker.ld -Wl,--gc-sections -Wl,-Map=${CMAKE_CURRENT_BINARY_DIR}/stm32f103c8_baremetal.map -specs=nano.specs -u _printf_float -lm")

add_executable(stm32f103c8_baremetal.elf
    src/startup_stm32f103c8.s
    src/main.c
)

set(OBJCOPY arm-none-eabi-objcopy)
add_custom_command(TARGET stm32f103c8_baremetal.elf POST_BUILD
    COMMAND ${OBJCOPY} -O binary stm32f103c8_baremetal.elf stm32f103c8_baremetal.bin
    COMMAND ${OBJCOPY} -O ihex stm32f103c8_baremetal.elf stm32f103c8_baremetal.hex
    COMMENT "Generating .bin and .hex firmware artifacts"
)
