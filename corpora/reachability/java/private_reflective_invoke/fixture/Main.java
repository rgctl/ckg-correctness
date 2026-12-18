package fixture;

import java.lang.reflect.Method;

class Vault {
    private void secret() {
        System.out.println("Vault.secret");
    }

    private void decoy() {
        System.out.println("Vault.decoy");
    }
}

public class Main {
    static void open(Vault v) throws Exception {
        Method m = Vault.class.getDeclaredMethod("secret");
        m.setAccessible(true);
        m.invoke(v); // @call priv_reflect
    }

    public static void main(String[] args) throws Exception {
        open(new Vault());
    }
}
