#include <stdbool.h>
const char *axxt_start(const char *path, bool demo);
char *axxt_login_fetch(void);
void axxt_login_closed(const char *, const char *);
char *axxt_exam_fetch(void);
void axxt_exam_free(char *);
void axxt_exam_deliver(const char *);
