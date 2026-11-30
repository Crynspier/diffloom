#include <assert.h>
#include <stdio.h>
#include <string.h>
#include "diffloom.h"

int main(void) {
    assert(diffloom_abi_version() >= 3);

    DiffloomDiff *h = diffloom_diff_handle_new("hello world", "hello brave world");
    assert(h != NULL);
    assert(diffloom_diff_handle_len(h) == 3);
    assert(diffloom_diff_handle_op(h, 0) == 0);
    assert(diffloom_diff_handle_op(h, 1) == 1);
    char *mid = diffloom_diff_handle_text(h, 1);
    assert(mid != NULL && strcmp(mid, "brave ") == 0);
    diffloom_free_string(mid);
    diffloom_diff_handle_free(h);

    char *patch = diffloom_patch_make("The quick brown fox", "The quick red fox");
    assert(patch != NULL);
    char *applied = diffloom_patch_apply(patch, "The quick brown fox");
    assert(applied != NULL && strcmp(applied, "The quick red fox") == 0);
    diffloom_free_string(applied);
    diffloom_free_string(patch);

    char *m = diffloom_match("hello brave world", "brave", 0);
    assert(m != NULL && strcmp(m, "6") == 0);
    diffloom_free_string(m);

    char *miss = diffloom_match("zzzzzzzzzz", "abcde", 0);
    assert(miss != NULL && strcmp(miss, "-1") == 0);
    diffloom_free_string(miss);

    printf("C ABI smoke test passed (ABI v%d)\n", diffloom_abi_version());
    return 0;
}
