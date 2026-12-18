package fixture;

import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.reflect.Method;

@Retention(RetentionPolicy.RUNTIME)
@interface OnEvent {}

class Bus {
    @OnEvent
    void handle() {
        System.out.println("Bus.handle");
    }

    void unused() {
        System.out.println("Bus.unused");
    }
}

public class Main {
    static void dispatch(Bus b) throws Exception {
        for (Method m : Bus.class.getDeclaredMethods()) {
            if (m.isAnnotationPresent(OnEvent.class)) {
                m.invoke(b); // @call ann_dispatch
            }
        }
    }

    public static void main(String[] args) throws Exception {
        dispatch(new Bus());
    }
}
