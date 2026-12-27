package androidx.annotation;

import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;

/**
 * 只为本仓库里需要编译的第三方源码（陶瓦联机 Terracotta）提供的空注解存根：
 * 我们的 APK 不引入 androidx，编译期只用到这个标记。
 */
@Retention(RetentionPolicy.CLASS)
@Target({ElementType.METHOD, ElementType.PARAMETER, ElementType.FIELD, ElementType.TYPE,
        ElementType.LOCAL_VARIABLE})
public @interface Nullable {
}
