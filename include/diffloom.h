#ifndef DIFFLOOM_H
#define DIFFLOOM_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

int diffloom_abi_version(void);

/*
 * Returns a thread-local borrowed pointer to the last recorded FFI error
 * message on the calling thread, or NULL if no error has occurred.
 * Owned by Diffloom; do NOT pass to diffloom_free_string().
 * Valid until the next FFI call on the SAME thread.
 */
const char *diffloom_last_error(void);

typedef struct DiffloomDiff DiffloomDiff;

DiffloomDiff *diffloom_diff_handle_new(const char *old_text, const char *new_text);
size_t diffloom_diff_handle_len(const DiffloomDiff *handle);
int diffloom_diff_handle_op(const DiffloomDiff *handle, size_t index);
char *diffloom_diff_handle_text(const DiffloomDiff *handle, size_t index);
void diffloom_diff_handle_free(DiffloomDiff *handle);

char *diffloom_diff(const char *old_text, const char *new_text);
char *diffloom_diff_json(const char *old_text, const char *new_text);
char *diffloom_patch_make(const char *old_text, const char *new_text);
char *diffloom_patch_apply(const char *patch_text, const char *input_text);
char *diffloom_patch_apply_json(const char *patch_text, const char *input_text);

char *diffloom_match(const char *text, const char *pattern, uint64_t location);
char *diffloom_inspect(const char *patch_text);

void diffloom_free_string(char *value);

#ifdef __cplusplus
}
#endif

#endif
