package fixture;

import java.util.function.Function;
import java.util.function.IntUnaryOperator;

public class Main {
    static String fmt(String s) {
        System.out.println("Main.fmt(String)");
        return s;
    }

    static int fmt(int n) {
        System.out.println("Main.fmt(int)");
        return n + 1;
    }

    static void runString() {
        Function<String, String> f = Main::fmt;
        f.apply("hi"); // @call ref_str
    }

    static void runInt() {
        IntUnaryOperator g = Main::fmt;
        g.applyAsInt(5); // @call ref_int
    }

    public static void main(String[] args) {
        runString();
        runInt();
    }
}
