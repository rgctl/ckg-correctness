package app;

import internal.Secret;
import java.lang.reflect.Method;

public class Main {
    public static void run(Secret s) throws Exception {
        Method m = Secret.class.getDeclaredMethod("reveal");
        m.setAccessible(true);
        m.invoke(s); // @call jpms_reflect
    }

    public static void main(String[] args) throws Exception {
        run(new Secret());
    }
}
