cmake_minimum_required(VERSION 3.20)
project(STM32F103C8T6 C ASM)

add_executable(${PROJECT_NAME} src/main.c)
target_link_options(${PROJECT_NAME} PRIVATE -T${CMAKE_CURRENT_SOURCE_DIR}/linker.ld)

# Produce the raw .bin the UART/AN3155 flasher reads. The toolchain emits .elf
# only, so without this step trigger_flash would have to fall back to the ELF.
add_custom_command(TARGET ${PROJECT_NAME} POST_BUILD
    COMMAND arm-none-eabi-objcopy -O binary $<TARGET_FILE:${PROJECT_NAME}> ${CMAKE_CURRENT_BINARY_DIR}/${PROJECT_NAME}.bin
    COMMENT "Generating raw binary ${PROJECT_NAME}.bin"
)
