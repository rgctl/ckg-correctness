package fixture;

import java.lang.invoke.CallSite;
import java.lang.invoke.LambdaMetafactory;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;

class Target {
    static void fire() {
        System.out.println("Target.fire");
    }

    static void decoy() {
        System.out.println("Target.decoy");
    }
}

public class Main {
    static void invoke() throws Throwable {
        MethodHandles.Lookup lookup = MethodHandles.lookup();
        MethodHandle impl = lookup.findStatic(Target.class, "fire", MethodType.methodType(void.class));
        CallSite site = LambdaMetafactory.metafactory(
            lookup,
            "run",
            MethodType.methodType(Runnable.class),
            MethodType.methodType(void.class),
            impl,
            MethodType.methodType(void.class)
        );
        Runnable r = (Runnable) site.getTarget().invokeExact();
        r.run(); // @call lmf_call
    }

    public static void main(String[] args) throws Throwable {
        invoke();
    }
}
