package fixture;

import api.Base;
import ext.Sub;

public class Main {
    public static void main(String[] args) {
        new Base().invoke();
        new Sub().invoke();
    }
}
