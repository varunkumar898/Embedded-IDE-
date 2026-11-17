#pragma once
#include <stdint.h>
#include <stdbool.h>

#define GPIOA 0x40020000
#define GPIO_PIN_5 0x0020

void HAL_Init(void);
void HAL_GPIO_TogglePin(uint32_t port, uint32_t pin);
void HAL_Delay(uint32_t ms);
