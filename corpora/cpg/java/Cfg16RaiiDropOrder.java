// @contract CFG-16_RAII_DROP_ORDER
// @min_lang_version 8
// @constructs try_with_resources_statement, return_statement
// @assert CFG_PATH(open_first, open_second)
// @assert CFG_PATH(open_second, try_body)
// @assert CFG_PATH(try_body, close_second)
// @assert CFG_PATH(close_second, close_first)
// @assert NO_CFG_PATH(close_first, close_second)
// @assert NO_CFG_PATH(close_first, open_first)
package cpgspec;

public class Cfg16RaiiDropOrder {
    private static final class FirstRes implements AutoCloseable {
        @Override
        public void close() {
            int dropped = 1; // @site close_first
            if (dropped < 0) {
                throw new IllegalStateException();
            }
        }
    }

    private static final class SecondRes implements AutoCloseable {
        @Override
        public void close() {
            int dropped = 2; // @site close_second
            if (dropped < 0) {
                throw new IllegalStateException();
            }
        }
    }

    public static int run() {
        try (FirstRes first = new FirstRes(); // @site open_first
             SecondRes second = new SecondRes()) { // @site open_second
            return 1; // @site try_body
        }
    }
}
