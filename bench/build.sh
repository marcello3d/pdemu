#!/bin/sh
# Builds the speed test: bench/SpeedTest.pdx
set -e; cd "$(dirname "$0")"; SDK=${PLAYDATE_SDK_PATH:-$HOME/Developer/PlaydateSDK}
arm-none-eabi-gcc -mthumb -mcpu=cortex-m7 -mfloat-abi=hard -mfpu=fpv5-sp-d16 -D__FPU_USED=1 -O2 -fno-ipa-ra -mword-relocations -fno-common -ffunction-sections -fdata-sections -DTARGET_PLAYDATE=1 -DTARGET_EXTENSION=1 -I "$SDK/C_API" -w \
  -nostartfiles -T"$SDK/C_API/buildsupport/link_map.ld" -Wl,--gc-sections,--no-warn-mismatch,--emit-relocs main.c "$SDK/C_API/buildsupport/setup.c" -o Source/pdex.elf
if arm-none-eabi-readelf -r Source/pdex.elf | grep -E 'MOVW|MOVT' >/dev/null; then echo "addresses that the Playdate cannot adjust"; exit 1; fi
"$SDK/bin/pdc" Source SpeedTest.pdx
