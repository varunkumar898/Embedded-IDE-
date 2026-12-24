#ifndef __STM32F4XX_HAL_H
#define __STM32F4XX_HAL_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    volatile uint32_t MODER;
    volatile uint32_t OTYPER;
    volatile uint32_t OSPEEDR;
    volatile uint32_t PUPDR;
    volatile uint32_t IDR;
    volatile uint32_t ODR;
    volatile uint32_t BSRR;
    volatile uint32_t LCKR;
    volatile uint32_t AFR[2];
} GPIO_TypeDef;

#define PERIPH_BASE     0x40000000UL
#define AHB1PERIPH_BASE (PERIPH_BASE + 0x00020000UL)
#define GPIOA_BASE      (AHB1PERIPH_BASE + 0x0000UL)
#define RCC_BASE        (AHB1PERIPH_BASE + 0x3800UL)
#define RCC_AHB1ENR     (*(volatile uint32_t *)(RCC_BASE + 0x30UL))

#define GPIOA           ((GPIO_TypeDef *)GPIOA_BASE)
#define GPIO_PIN_5      ((uint16_t)0x0020U)

#define __HAL_RCC_GPIOA_CLK_ENABLE() \
    do {                             \
        RCC_AHB1ENR |= (1UL << 0);   \
    } while (0)

static inline void HAL_Init(void) {
    /* Minimal bare-metal HAL init stub */
}

static inline void HAL_GPIO_TogglePin(GPIO_TypeDef *GPIOx, uint16_t GPIO_Pin) {
    GPIOx->ODR ^= GPIO_Pin;
}

static inline void HAL_Delay(volatile uint32_t Delay) {
    for (volatile uint32_t i = 0; i < Delay * 1000U; ++i) {
        __asm__ volatile("nop");
    }
}

#ifdef __cplusplus
}
#endif

#endif /* __STM32F4XX_HAL_H */
