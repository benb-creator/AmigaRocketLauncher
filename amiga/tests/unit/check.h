/* The unit tests' checks. A test is a function "void test_<name>(void)" at the start of a line
   in a file of tests/unit; the Makefile finds them. */
#ifndef ARL_TESTS_CHECK_H
#define ARL_TESTS_CHECK_H

#define CHECK(condition) \
    do { \
        if (!(condition)) \
            test_fail(__FILE__, __LINE__, #condition); \
    } while (0)

void test_fail(const char *file, int line, const char *what);
/* A path in the tests' own empty folder; the buffer is reused by the next call. */
const char *test_path(const char *name);

#endif
