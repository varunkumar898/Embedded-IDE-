# Embedded IDE Hardware Safety and Export Control Notice

**Document Version:** 1.0.0  
**Effective Date:** YYYY-MM-DD  

> [!WARNING]
> **LEGAL NOTICE & DISCLAIMER:**  
> This notice is a working technical disclosure regarding electrical safety, high-risk systems, and export compliance. It is **not legally final** and does not constitute formal legal counsel. A qualified trade compliance and safety attorney must review this document prior to commercial release. `[LEGAL REVIEW]`

---

## 1. Hardware Operation and Electrical Safety

### 1.1 Voltage Level Compatibility
* Most target microcontrollers supported by this IDE (including STM32F1, STM32F4, STM32H7, and RP2040) operate on **3.3V DC logic levels**.
* Applying 5V power or non-tolerant 5V signals to non-5V-tolerant GPIO pins or SWD debug lines (SWCLK/SWDIO) will cause irreversible damage to the microcontroller or debug probe.
* Users are responsible for verifying pin voltage tolerance in the target microcontroller datasheet prior to connecting external hardware. `[LEGAL REVIEW]`

### 1.2 Power Supply Isolation
* When interfacing an ST-LINK V2 probe with a development board (such as the STM32F103 Blue Pill), **do not connect both the ST-LINK 3.3V supply pin and an external USB cable to the development board simultaneously**.
* Power conflicts between multiple regulators can permanently damage the host USB port, debug probe, or target board.

### 1.3 Flash Wear and Write Protection
* Microcontroller internal flash memory has limited erase/write endurance (typically 10,000 to 100,000 cycles).
* Setting option byte write-protection or readout protection (RDP Level 2) can permanently lock the target silicon against further programming. The user assumes all risk associated with hardware bricking. `[LEGAL REVIEW]`

---

## 2. Prohibition on Safety-Critical Applications

> [!CAUTION]
> **NOT FOR CRITICAL LIFE-SUPPORT OR HAZARDOUS SYSTEMS:**  
> The Software, the compiler toolchains, sample projects, and generated firmware binaries are **not certified, tested, or designed for use in safety-critical, life-support, medical, automotive, railway, aviation, aerospace, or nuclear facility applications**. `[LEGAL REVIEW]`
> 
> The user agrees not to deploy firmware compiled by or flashed through this Software in any environment where failure or malfunction could foreseeably result in death, personal injury, severe physical damage, or environmental catastrophe, without rigorous, independent testing and third-party certification. `[LEGAL REVIEW]`

---

## 3. Export Controls and International Trade Compliance

1. **Regulatory Scope:** Embedded software development tools, cryptographic libraries, and hardware interfaces may be subject to national and international export control regimes, including the **United States Export Administration Regulations (EAR)** and **European Union Dual-Use Regulations**. `[LEGAL REVIEW]`
2. **User Responsibility:** The user is solely responsible for determining the export classification (ECCN), obtaining necessary export or import licenses, and ensuring compliance with applicable trade restrictions when transferring, exporting, or re-exporting Software, firmware source code, or compiled embedded binaries. `[LEGAL REVIEW]`
3. **Prohibited Destinations:** The Software may not be downloaded, exported, or re-exported into any country or territory subject to comprehensive trade embargoes or to individuals or entities listed on denied persons or restricted parties registries. `[LEGAL REVIEW]`
