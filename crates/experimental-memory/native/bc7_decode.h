#ifndef FOX_BC7_DECODE_H
#define FOX_BC7_DECODE_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

/* Combines entropy decoding and block reconstruction. Scratch needs 32
   bytes per BC7 output block. Extra scratch is untouched. Buffers are
   borrowed and disjoint. On failure, discard the output and scratch. */
int32_t fox_bc7_decode(const uint8_t *input, size_t input_size,
    const uint16_t *frequencies, size_t frequency_count,
    const uint8_t *controls, size_t control_size,
    const uint8_t *dictionary, size_t dictionary_size,
    uint8_t *scratch, size_t scratch_size, uint8_t *output, size_t output_size);

/* Windows x64 ABI. Inputs and output are borrowed and disjoint. Scratch is
   owned by the calling thread inside the DLL and released at thread exit.
   Zero indicates success. Discard output on failure. */
int32_t fox_bc7_decode_v1(const uint8_t *input, uint64_t input_size,
    const uint16_t *frequencies, uint64_t frequency_count,
    const uint8_t *controls, uint64_t control_size,
    const uint8_t *dictionary, uint64_t dictionary_size,
    uint8_t *output, uint64_t output_size);

/* Windows x64 ABI. Inputs and output are borrowed and disjoint. Scratch is
   owned by the calling thread inside the DLL and released at thread exit.
   Zero indicates success. Discard output on failure. */
int32_t fox_bc7_decode_v1(const uint8_t *input, uint64_t input_size,
    const uint16_t *frequencies, uint64_t frequency_count,
    const uint8_t *controls, uint64_t control_size,
    const uint8_t *dictionary, uint64_t dictionary_size,
    uint8_t *output, uint64_t output_size);

#ifdef __cplusplus
}
#endif
#endif
