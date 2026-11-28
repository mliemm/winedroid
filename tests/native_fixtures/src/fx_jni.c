#include <jni.h>
#include <pthread.h>
#include <stdarg.h>
#include <stddef.h>
#include <string.h>

static jint registered_add(JNIEnv *env, jclass type, jint left, jint right)
{
    return left + right;
}

jint JNI_OnLoad(JavaVM *vm, void *reserved)
{
    JNIEnv *env = NULL;
    jclass type;
    JNINativeMethod methods[] = {
        {"registeredAdd", "(II)I", (void *)registered_add},
    };
    if ((*vm)->GetEnv(vm, (void **)&env, JNI_VERSION_1_6) != JNI_OK) {
        return JNI_ERR;
    }
    type = (*env)->FindClass(env, "fx/Native");
    if (type == NULL) {
        return JNI_ERR;
    }
    if ((*env)->RegisterNatives(env, type, methods, 1) != JNI_OK) {
        return JNI_ERR;
    }
    return JNI_VERSION_1_6;
}

jint Java_fx_Native_stringLength(JNIEnv *env, jclass type, jstring text)
{
    const char *chars = (*env)->GetStringUTFChars(env, text, NULL);
    jint length;
    if (chars == NULL) {
        return -1;
    }
    length = (jint)strlen(chars);
    (*env)->ReleaseStringUTFChars(env, text, chars);
    return length;
}

jstring Java_fx_Native_greeting(JNIEnv *env, jclass type)
{
    return (*env)->NewStringUTF(env, "fx_jni");
}

jint Java_fx_Native_callLength(JNIEnv *env, jclass type, jstring text)
{
    jclass string_class = (*env)->FindClass(env, "java/lang/String");
    jmethodID length_method;
    if (string_class == NULL) {
        return -1;
    }
    length_method = (*env)->GetMethodID(env, string_class, "length", "()I");
    if (length_method == NULL) {
        return -2;
    }
    return (*env)->CallIntMethod(env, text, length_method);
}

void Java_fx_Native_callPing(JNIEnv *env, jclass type)
{
    jmethodID ping = (*env)->GetStaticMethodID(env, type, "ping", "()V");
    if (ping == NULL) {
        return;
    }
    (*env)->CallStaticVoidMethod(env, type, ping);
}

jint Java_fx_Native_arrayLength(JNIEnv *env, jclass type, jarray array)
{
    return (*env)->GetArrayLength(env, array);
}

void Java_fx_Native_throwState(JNIEnv *env, jclass type)
{
    jclass exception = (*env)->FindClass(env, "java/lang/IllegalStateException");
    if (exception == NULL) {
        return;
    }
    (*env)->ThrowNew(env, exception, "fx_jni");
}

static jlong call_static_long(JNIEnv *env, jclass type, jmethodID method, ...)
{
    va_list arguments;
    jlong result;
    va_start(arguments, method);
    result = (*env)->CallStaticLongMethodV(env, type, method, arguments);
    va_end(arguments);
    return result;
}

jlong Java_fx_Native_callStaticLong(JNIEnv *env, jclass type, jlong value)
{
    jmethodID scale = (*env)->GetStaticMethodID(env, type, "scale", "(JI)J");
    if (scale == NULL) {
        return -1;
    }
    return call_static_long(env, type, scale, value, (jint)3);
}

static void call_static_void(JNIEnv *env, jclass type, jmethodID method, ...)
{
    va_list arguments;
    va_start(arguments, method);
    (*env)->CallStaticVoidMethodV(env, type, method, arguments);
    va_end(arguments);
}

void Java_fx_Native_callStaticVoid(JNIEnv *env, jclass type, jint value)
{
    jmethodID record = (*env)->GetStaticMethodID(env, type, "record", "(I)V");
    if (record == NULL) {
        return;
    }
    call_static_void(env, type, record, value + 1);
}

jbyteArray Java_fx_Native_xorBytes(JNIEnv *env, jclass type, jbyteArray input, jint key)
{
    jsize length = (*env)->GetArrayLength(env, input);
    jbyte *bytes = (*env)->GetByteArrayElements(env, input, NULL);
    jbyteArray output;
    jsize index;
    if (bytes == NULL) {
        return NULL;
    }
    for (index = 0; index < length; index++) {
        bytes[index] = (jbyte)(bytes[index] ^ key);
    }
    output = (*env)->NewByteArray(env, length);
    if (output != NULL) {
        (*env)->SetByteArrayRegion(env, output, 0, length, bytes);
    }
    (*env)->ReleaseByteArrayElements(env, input, bytes, JNI_ABORT);
    return output;
}

void Java_fx_Native_overflowRegion(JNIEnv *env, jclass type, jbyteArray output)
{
    jbyte bytes[2] = {1, 2};
    (*env)->SetByteArrayRegion(env, output, 1, 2, bytes);
}

void Java_fx_Native_incrementInPlace(JNIEnv *env, jclass type, jbyteArray data)
{
    jbyte *bytes = (*env)->GetByteArrayElements(env, data, NULL);
    if (bytes == NULL) {
        return;
    }
    bytes[0] = (jbyte)(bytes[0] + 1);
    (*env)->ReleaseByteArrayElements(env, data, bytes, 0);
}

static jbyte *pinned_bytes;

void Java_fx_Native_pinBytes(JNIEnv *env, jclass type, jbyteArray data)
{
    pinned_bytes = (*env)->GetByteArrayElements(env, data, NULL);
}

void Java_fx_Native_bumpPinnedAndRelease(JNIEnv *env, jclass type, jbyteArray data)
{
    pinned_bytes[0] = (jbyte)(pinned_bytes[0] + 1);
    (*env)->ReleaseByteArrayElements(env, data, pinned_bytes, 0);
    pinned_bytes = NULL;
}

static JavaVM *attach_vm;
static jclass attach_type;
static const char *attach_name;
static jint attach_result;
static pthread_t attach_thread;

static void *attached_main(void *argument)
{
    JavaVM *vm = attach_vm;
    JNIEnv *env = NULL;
    JNIEnv *current = NULL;
    JavaVMAttachArgs args = {JNI_VERSION_1_6, attach_name, NULL};
    jint before = (*vm)->GetEnv(vm, (void **)&current, JNI_VERSION_1_6);
    jint attached = (*vm)->AttachCurrentThread(vm, &env, attach_name == NULL ? NULL : &args);
    jint during;
    jint detached;
    jint after;
    jint flags = 0;
    jmethodID record;
    if (attached != JNI_OK) {
        attach_result = -1;
        return NULL;
    }
    record = (*env)->GetStaticMethodID(env, attach_type, "recordCurrentThread", "()V");
    if (record != NULL) {
        call_static_void(env, attach_type, record);
    }
    if ((*env)->GetFieldID(env, attach_type, "counter", "I") == NULL) {
        flags += 100000;
    }
    during = (*vm)->GetEnv(vm, (void **)&current, JNI_VERSION_1_6);
    if (current != env) {
        flags += 200000;
    }
    detached = (*vm)->DetachCurrentThread(vm);
    after = (*vm)->GetEnv(vm, (void **)&current, JNI_VERSION_1_6);
    attach_result = flags - 10000 * before - 1000 * attached - 100 * during - 10 * detached - after;
    return NULL;
}

jint Java_fx_Native_startAttached(JNIEnv *env, jclass type, jstring name)
{
    attach_name = NULL;
    if (name != NULL) {
        attach_name = (*env)->GetStringUTFChars(env, name, NULL);
    }
    if ((*env)->GetJavaVM(env, &attach_vm) != JNI_OK) {
        return -1;
    }
    attach_type = (jclass)(*env)->NewGlobalRef(env, type);
    attach_result = -2;
    return pthread_create(&attach_thread, NULL, attached_main, NULL);
}

jint Java_fx_Native_joinAttached(JNIEnv *env, jclass type, jstring name)
{
    pthread_join(attach_thread, NULL);
    (*env)->DeleteGlobalRef(env, attach_type);
    if (name != NULL) {
        (*env)->ReleaseStringUTFChars(env, name, attach_name);
    }
    return attach_result;
}

jint Java_fx_Native_attachInsideNative(JNIEnv *env, jclass type)
{
    JavaVM *vm = NULL;
    JNIEnv *attached = NULL;
    if ((*env)->GetJavaVM(env, &vm) != JNI_OK) {
        return -1;
    }
    if ((*vm)->AttachCurrentThread(vm, &attached, NULL) != JNI_OK) {
        return -2;
    }
    return attached == env;
}

jint Java_fx_Native_detachInsideNative(JNIEnv *env, jclass type)
{
    JavaVM *vm = NULL;
    if ((*env)->GetJavaVM(env, &vm) != JNI_OK) {
        return -1;
    }
    return (*vm)->DetachCurrentThread(vm);
}
